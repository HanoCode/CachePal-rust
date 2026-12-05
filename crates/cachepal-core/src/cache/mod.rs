//! 缓存模块
//! 提供各种缓存功能以优化性能

pub mod ai_scan_cache;

pub use ai_scan_cache::{
    AIScanCache, AIScanCacheEntry, DiskAnalysisResult, DiskAnalysisScanMode, scan_disk_with_cache,
};
