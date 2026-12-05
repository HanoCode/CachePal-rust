//! AI磁盘扫描缓存模块
//! 解决AI工具/会话的4-5秒磁盘扫描未加缓存的问题
//! 
//! 缓存策略：
//! 1. 内存缓存：使用moka的高性能缓存
//! 2. 磁盘缓存：序列化到本地文件系统
//! 3. 会话缓存：同一会话内的多次请求复用结果
//! 
//! 缓存键：session_id:path:scan_mode

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use moka::sync::Cache;
use serde::{Deserialize, Serialize};
use tokio::{
    fs,
    sync::RwLock,
    time::{sleep, Instant},
};
use chrono;

use crate::diskanalysis::{Coverage, Entry, DirNode};
use std::collections::HashMap;

/// AI磁盘扫描模式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiskAnalysisScanMode {
    /// 快速扫描（仅索引文件）
    Quick,
    /// 完整扫描
    Full,
    /// 增量扫描
    Incremental,
}

/// AI磁盘分析结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskAnalysisResult {
    /// 总大小（字节）
    pub total_size: i64,
    /// 可回收大小（字节）
    pub reclaimable_size: i64,
    /// 文件数量
    pub file_count: i64,
    /// 扫描耗时（毫秒）
    pub scan_duration_ms: u64,
    /// 扫描时间
    pub scanned_at: chrono::DateTime<chrono::Utc>,
    /// 详细分析结果
    pub details: DiskAnalysisDetails,
}

/// 磁盘分析详情
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskAnalysisDetails {
    /// 大文件列表
    pub large_files: Vec<Entry>,
    /// 目录结构
    pub directory_tree: Option<DirNode>,
    /// 覆盖率统计
    pub coverage: Coverage,
    /// 按类型统计
    pub type_stats: HashMap<String, FileTypeStats>,
}

/// 文件类型统计
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTypeStats {
    pub count: i64,
    pub total_size: i64,
    pub avg_size: i64,
}

/// 缓存统计信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheStats {
    /// 缓存条目数量
    pub cache_size: usize,
    /// 内存使用量（MB）
    pub memory_usage_mb: f64,
}

/// AI磁盘扫描缓存结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AIScanCacheEntry {
    /// 扫描结果
    pub result: DiskAnalysisResult,
    /// 创建时间戳（毫秒）
    pub created_at: u64,
    /// 过期时间戳（毫秒）
    pub expires_at: u64,
    /// 扫描路径
    pub path: String,
    /// 扫描模式
    pub scan_mode: DiskAnalysisScanMode,
    /// 会话ID
    pub session_id: String,
}

impl AIScanCacheEntry {
    /// 检查缓存是否有效
    pub fn is_valid(&self) -> bool {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        now < self.expires_at
    }

    /// 检查是否匹配给定的查询
    pub fn matches(&self, session_id: &str, path: &str, scan_mode: DiskAnalysisScanMode) -> bool {
        self.session_id == session_id 
            && self.path == path 
            && self.scan_mode == scan_mode
            && self.is_valid()
    }
}

/// AI磁盘扫描缓存管理器
#[derive(Clone)]
pub struct AIScanCache {
    /// 内存缓存：最大100个条目，TTL 5分钟
    memory_cache: Arc<Cache<String, AIScanCacheEntry>>,
    /// 磁盘缓存目录
    cache_dir: PathBuf,
    /// 清理任务锁
    cleanup_lock: Arc<RwLock<bool>>,
}

impl AIScanCache {
    /// 创建新的缓存管理器
    pub fn new(cache_dir: impl AsRef<Path>) -> Self {
        let cache_dir = cache_dir.as_ref().to_path_buf();
        
        // 创建内存缓存
        let memory_cache = Cache::builder()
            .max_capacity(100)
            .time_to_live(Duration::from_secs(300)) // 5分钟
            .time_to_idle(Duration::from_secs(60)) // 1分钟未访问则淘汰
            .build();
        
        let instance = Self {
            memory_cache: Arc::new(memory_cache),
            cache_dir,
            cleanup_lock: Arc::new(RwLock::new(false)),
        };
        
        // 启动后台清理任务
        tokio::spawn(instance.clone().cleanup_task());
        
        instance
    }

    /// 生成缓存键
    fn cache_key(session_id: &str, path: &str, scan_mode: DiskAnalysisScanMode) -> String {
        format!("{}:{}:{:?}", session_id, path, scan_mode)
    }

    /// 获取缓存结果
    pub async fn get(
        &self,
        session_id: &str,
        path: &Path,
        scan_mode: DiskAnalysisScanMode,
    ) -> Option<DiskAnalysisResult> {
        let path_str = path.to_string_lossy().to_string();
        let key = Self::cache_key(session_id, &path_str, scan_mode);
        
        // 1. 先查内存缓存
        if let Some(entry) = self.memory_cache.get(&key) {
            if entry.is_valid() {
                log::debug!("AI扫描缓存命中（内存）: key={}", key);
                return Some(entry.result.clone());
            }
        }
        
        // 2. 再查磁盘缓存
        if let Some(entry) = self.load_disk_entry(&key).await {
            if entry.is_valid() {
                // 重新放入内存缓存
                self.memory_cache.insert(key.clone(), entry.clone());
                log::debug!("AI扫描缓存命中（磁盘）: key={}", key);
                return Some(entry.result.clone());
            }
        }
        
        None
    }

    /// 设置缓存结果
    pub async fn set(
        &self,
        session_id: &str,
        path: &Path,
        scan_mode: DiskAnalysisScanMode,
        result: DiskAnalysisResult,
    ) {
        let path_str = path.to_string_lossy().to_string();
        let key = Self::cache_key(session_id, &path_str, scan_mode);
        
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        
        let entry = AIScanCacheEntry {
            result: result.clone(),
            created_at: now,
            expires_at: now + 300_000, // 5分钟后过期
            path: path_str,
            scan_mode,
            session_id: session_id.to_string(),
        };
        
        // 1. 存入内存缓存
        self.memory_cache.insert(key.clone(), entry.clone());
        
        // 2. 异步存入磁盘缓存
        let cache_dir = self.cache_dir.clone();
        let key_for_log = key.clone();
        tokio::spawn(async move {
            if let Err(e) = save_disk_entry(&cache_dir, &key, &entry).await {
                log::warn!("保存AI扫描缓存到磁盘失败: {} - {}", key, e);
            }
        });
        
        log::debug!("AI扫描缓存已设置: key={}", key_for_log);
    }

    /// 清理指定会话的缓存
    pub async fn clear_session(&self, session_id: &str) {
        let mut keys_to_remove = Vec::new();
        
        // 找出所有匹配的键
        for key in self.memory_cache.iter().map(|(k, _)| k) {
            if key.starts_with(session_id) {
                keys_to_remove.push(key.to_string());
            }
        }
        
        // 从内存缓存中移除
        for key in keys_to_remove {
            self.memory_cache.remove(&key);
        }
        
        // 异步清理磁盘缓存
        let cache_dir = self.cache_dir.clone();
        let session_id_for_task = session_id.to_string();
        let session_id_for_log = session_id.to_string();
        tokio::spawn(async move {
            if let Err(e) = clear_session_disk_cache(&cache_dir, &session_id_for_task).await {
                log::warn!("清理会话磁盘缓存失败: {} - {}", session_id_for_task, e);
            }
        });
        
        log::info!("已清理AI扫描会话缓存: session={}", session_id_for_log);
    }

    /// 加载磁盘缓存条目
    async fn load_disk_entry(&self, key: &str) -> Option<AIScanCacheEntry> {
        let file_path = self.cache_dir.join(sanitize_key(key));
        
        match fs::read(&file_path).await {
            Ok(data) => {
                match bincode::deserialize::<AIScanCacheEntry>(&data) {
                    Ok(entry) => Some(entry),
                    Err(e) => {
                        log::warn!("解析磁盘缓存失败: {} - {}", key, e);
                        // 删除损坏的文件
                        let _ = fs::remove_file(&file_path).await;
                        None
                    }
                }
            }
            Err(_) => None,
        }
    }

    /// 获取缓存统计信息
    pub fn get_stats(&self) -> CacheStats {
        CacheStats {
            cache_size: self.memory_cache.iter().count(),
            memory_usage_mb: self.get_memory_usage_mb(),
        }
    }
    
    /// 获取内存使用情况（估算）
    fn get_memory_usage_mb(&self) -> f64 {
        // 简单估算：每个条目约1KB
        (self.memory_cache.iter().count() as f64) * 0.001
    }
    
    /// 后台清理任务
    async fn cleanup_task(self) {
        loop {
            sleep(Duration::from_secs(600)).await; // 每10分钟清理一次
            
            // 防止并发清理
            if *self.cleanup_lock.read().await {
                continue;
            }
            
            let mut lock = self.cleanup_lock.write().await;
            *lock = true;
            
            // 清理过期缓存
            self.cleanup_expired().await;
            
            // 清理磁盘缓存文件
            if let Err(e) = cleanup_disk_cache(&self.cache_dir).await {
                log::warn!("清理磁盘缓存失败: {}", e);
            }
            
            *lock = false;
        }
    }

    /// 清理过期缓存
    async fn cleanup_expired(&self) {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        
        let mut keys_to_remove = Vec::new();
        
        // 找出过期的键
        for (key, entry) in self.memory_cache.iter() {
            if now >= entry.expires_at {
                keys_to_remove.push(key.to_string());
            }
        }
        
        // 移除过期缓存
        let count = keys_to_remove.len();
        for key in keys_to_remove {
            self.memory_cache.remove(&key);
        }
        
        if count > 0 {
            log::info!("清理了{}个过期的AI扫描缓存条目", count);
        }
    }
}

/// 保存条目到磁盘
async fn save_disk_entry(cache_dir: &Path, key: &str, entry: &AIScanCacheEntry) -> std::io::Result<()> {
    // 确保缓存目录存在
    fs::create_dir_all(cache_dir).await?;
    
    let file_path = cache_dir.join(sanitize_key(key));
    let data = bincode::serialize(entry)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    
    // 写入临时文件，然后原子重命名
    let temp_path = file_path.with_extension(".tmp");
    fs::write(&temp_path, &data).await?;
    fs::rename(&temp_path, &file_path).await?;
    
    Ok(())
}

/// 清理会话的磁盘缓存
async fn clear_session_disk_cache(cache_dir: &Path, session_id: &str) -> std::io::Result<()> {
    let entries = match fs::read_dir(cache_dir).await {
        Ok(entries) => entries,
        Err(_) => return Ok(()), // 目录不存在
    };
    
    let mut cleaned = 0;
    let mut entries_stream = entries;
    
    while let Some(entry) = entries_stream.next_entry().await? {
        let path = entry.path();
        if path.is_file() {
            let filename = path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            
            if filename.starts_with(session_id) {
                fs::remove_file(&path).await?;
                cleaned += 1;
            }
        }
    }
    
    if cleaned > 0 {
        log::debug!("清理了{}个会话磁盘缓存文件: session={}", cleaned, session_id);
    }
    
    Ok(())
}

/// 清理磁盘缓存
async fn cleanup_disk_cache(cache_dir: &Path) -> std::io::Result<()> {
    let entries = match fs::read_dir(cache_dir).await {
        Ok(entries) => entries,
        Err(_) => return Ok(()), // 目录不存在
    };
    
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    
    let mut cleaned = 0;
    let mut entries_stream = entries;
    
    while let Some(entry) = entries_stream.next_entry().await? {
        let path = entry.path();
        if path.is_file() {
            // 读取文件并检查是否过期
            if let Ok(data) = fs::read(&path).await {
                if let Ok(cache_entry) = bincode::deserialize::<AIScanCacheEntry>(&data) {
                    if now >= cache_entry.expires_at {
                        fs::remove_file(&path).await?;
                        cleaned += 1;
                    }
                } else {
                    // 解析失败，删除损坏的文件
                    fs::remove_file(&path).await?;
                    cleaned += 1;
                }
            }
        }
    }
    
    if cleaned > 0 {
        log::debug!("磁盘缓存清理完成，删除了{}个文件", cleaned);
    }
    
    Ok(())
}

/// 清理键名，使其适合作为文件名
fn sanitize_key(key: &str) -> String {
    key.replace([':', '/', '\\', '*', '?', '"', '<', '>', '|'], "_")
}

/// 带缓存的磁盘扫描：命中缓存直接返回，否则调用 `scan` 执行真实扫描并写回缓存。
///
/// 这里只负责缓存编排，不内置任何扫描实现——调用方把实际的扫描流程作为
/// 闭包传入，避免用一个假的扫描结果掩盖真实耗时。
pub async fn scan_disk_with_cache<F, Fut>(
    cache: &AIScanCache,
    session_id: &str,
    path: &Path,
    scan_mode: DiskAnalysisScanMode,
    scan: F,
) -> anyhow::Result<DiskAnalysisResult>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<DiskAnalysisResult>>,
{
    let start_time = Instant::now();

    if let Some(cached_result) = cache.get(session_id, path, scan_mode).await {
        log::debug!(
            "AI 磁盘扫描命中缓存，用时 {}ms, session={}, path={}",
            start_time.elapsed().as_millis(),
            session_id,
            path.display()
        );
        return Ok(cached_result);
    }

    log::debug!("AI 磁盘扫描开始: session={}, path={}", session_id, path.display());
    let disk_result = scan().await?;
    let elapsed = start_time.elapsed().as_millis() as u64;

    // 把真实耗时写进结果，便于诊断到底是哪一段慢。
    let mut disk_result = disk_result;
    disk_result.scan_duration_ms = elapsed;
    cache.set(session_id, path, scan_mode, disk_result.clone()).await;

    log::debug!(
        "AI 磁盘扫描完成并已缓存: {}ms, session={}, path={}",
        elapsed,
        session_id,
        path.display()
    );
    Ok(disk_result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use chrono::Utc;
    use std::collections::HashMap;

    #[tokio::test]
    async fn test_cache_basic_operations() {
        let temp_dir = tempdir().unwrap();
        let cache = AIScanCache::new(temp_dir.path());
        
        let session_id = "test_session";
        let path = Path::new("/test/path");
        let scan_mode = DiskAnalysisScanMode::Quick;
        
        let test_result = DiskAnalysisResult {
            total_size: 1000,
            reclaimable_size: 500,
            file_count: 10,
            scan_duration_ms: 100,
            scanned_at: Utc::now(),
            details: DiskAnalysisDetails {
                large_files: vec![],
                directory_tree: None,
                coverage: Coverage::default(),
                type_stats: HashMap::new(),
            },
        };
        
        // 测试设置缓存
        cache.set(session_id, path, scan_mode, test_result.clone()).await;
        
        // 测试获取缓存
        let cached = cache.get(session_id, path, scan_mode).await;
        assert!(cached.is_some());
        assert_eq!(cached.unwrap().total_size, 1000);
        
        // 测试清理会话缓存
        cache.clear_session(session_id).await;
        
        let after_clear = cache.get(session_id, path, scan_mode).await;
        assert!(after_clear.is_none());
    }
    
    /// 构造一个只统计调用次数的假扫描：用于验证缓存是否真的跳过了扫描。
    fn counting_scan(calls: std::sync::Arc<std::sync::atomic::AtomicUsize>) -> DiskAnalysisResult {
        calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        DiskAnalysisResult {
            total_size: 2000,
            reclaimable_size: 1000,
            file_count: 20,
            scan_duration_ms: 0,
            scanned_at: Utc::now(),
            details: DiskAnalysisDetails {
                large_files: vec![],
                directory_tree: None,
                coverage: Coverage::default(),
                type_stats: HashMap::new(),
            },
        }
    }

    #[tokio::test]
    async fn scan_cache_skips_repeated_scans_for_same_key() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        let temp_dir = tempdir().unwrap();
        let cache = AIScanCache::new(temp_dir.path());
        let calls = Arc::new(AtomicUsize::new(0));

        let session_id = "session-a";
        let path = Path::new("/tmp/fixture");
        let mode = DiskAnalysisScanMode::Quick;

        // 第一次：执行真实扫描。
        let first = scan_disk_with_cache(&cache, session_id, path, mode, {
            let calls = Arc::clone(&calls);
            move || {
                let calls = Arc::clone(&calls);
                async move { Ok(counting_scan(calls)) }
            }
        })
        .await
        .expect("首次扫描应成功");
        assert_eq!(first.total_size, 2000);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // 第二次：同一 session/path/mode，必须命中缓存、不再调用扫描。
        scan_disk_with_cache(&cache, session_id, path, mode, {
            let calls = Arc::clone(&calls);
            move || {
                let calls = Arc::clone(&calls);
                async move { Ok(counting_scan(calls)) }
            }
        })
        .await
        .expect("命中缓存应成功");
        assert_eq!(calls.load(Ordering::SeqCst), 1, "缓存命中时不应重复扫描");

        // 换成完整扫描模式：键不同，应重新扫描。
        scan_disk_with_cache(&cache, session_id, path, DiskAnalysisScanMode::Full, {
            let calls = Arc::clone(&calls);
            move || {
                let calls = Arc::clone(&calls);
                async move { Ok(counting_scan(calls)) }
            }
        })
        .await
        .expect("不同模式应重新扫描");
        assert_eq!(calls.load(Ordering::SeqCst), 2, "不同扫描模式不能复用缓存");
    }

    #[tokio::test]
    async fn clear_session_evicts_only_that_session() {
        let temp_dir = tempdir().unwrap();
        let cache = AIScanCache::new(temp_dir.path());
        let path = Path::new("/tmp/fixture");
        let mode = DiskAnalysisScanMode::Quick;

        let make = |total: i64| DiskAnalysisResult {
            total_size: total,
            reclaimable_size: 0,
            file_count: 1,
            scan_duration_ms: 0,
            scanned_at: Utc::now(),
            details: DiskAnalysisDetails {
                large_files: vec![],
                directory_tree: None,
                coverage: Coverage::default(),
                type_stats: HashMap::new(),
            },
        };
        cache.set("session-a", path, mode, make(1)).await;
        cache.set("session-b", path, mode, make(2)).await;

        cache.clear_session("session-a").await;

        assert!(cache.get("session-a", path, mode).await.is_none());
        assert_eq!(
            cache.get("session-b", path, mode).await.map(|r| r.total_size),
            Some(2),
            "清理一个会话不应影响其他会话"
        );
    }
}