//! 按源独立的采样 worker：每个源一个线程 + 有界请求通道。
//!
//! 移植自 mangodisk `sampling_workers.rs` 的核心协议：
//! - 通道容量 1：慢的原生查询不能排队堆积请求；
//! - 请求携带 generation，结果回调据此丢弃过期结果；
//! - 线程 panic/退出时由 dispatch 检测并 retire，派发器不会派生
//!   不可取消的原生查询。

use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use super::policy::SourceKind;
use super::schedule::Demand;

pub fn timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 一次采样请求；generation 用于丢弃过期结果。
#[derive(Debug, Clone)]
pub struct Request {
    pub generation: u64,
    pub baseline_generation: u64,
    pub requested_at_ms: u64,
    pub demand: Demand,
}

/// worker 完成的采样结果。
#[derive(Debug)]
pub struct Completion {
    pub source: SourceKind,
    pub generation: u64,
    pub baseline_generation: u64,
    pub requested_at_ms: u64,
    /// 读取耗时；freshness 用它判定慢查询。
    pub duration_ms: u64,
}

/// 派发器与 worker 之间的单向事件流。
#[derive(Debug)]
pub enum SamplingEvent {
    Wake,
    Completed(Box<Completion>),
}

/// 各源的默认采样间隔（毫秒）。
pub fn interval_ms(source: SourceKind, demand: &Demand) -> u64 {
    match source {
        SourceKind::Battery if !demand.battery => 30_000,
        SourceKind::Battery => 2_000,
        SourceKind::Cpu => 2_000,
        SourceKind::Memory => 3_000,
        SourceKind::Network => 1_000,
        SourceKind::Disk => 30_000,
        SourceKind::DiskIo => 2_000,
    }
}

/// 最新读数快照；由 worker 产生，协调器聚合，展示层消费。
#[derive(Debug, Clone, Default)]
pub struct ResidentReading {
    pub cpu_usage: f64,
    pub load1: f64,
    pub memory_total: u64,
    pub memory_used: u64,
    pub memory_pressure: u64,
    pub disk_total: i64,
    pub disk_used: i64,
    pub disk_free: i64,
    pub battery_percent: Option<i64>,
    pub battery_charging: bool,
    /// 单调递增；展示层据此去重。
    pub revision: u64,
}

/// 一次平台读取；返回值是当前读数快照。
pub type Reader = std::sync::Arc<dyn Fn(&Demand, u64) -> ResidentReading + Send + Sync>;

/// 采样线程：持有通道接收端，循环处理 Sample 请求。
pub struct Worker {
    pub source: SourceKind,
    requests: SyncSender<Request>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    /// 派生一个采样线程。reader 由调用方注入（测试可换成假读取器）。
    pub fn spawn(source: SourceKind, events: SyncSender<SamplingEvent>, reader: Reader) -> Self {
        let (requests, receiver) = sync_channel::<Request>(1);
        let thread = std::thread::Builder::new()
            .name(format!("sysres-{}", source.name()))
            .spawn(move || run_worker(source, events, receiver, reader))
            .expect("spawn sysres worker");
        Self {
            source,
            requests,
            thread: Some(thread),
        }
    }

    /// 发送一次采样请求。通道满（上一个查询还在跑）时丢弃——
    /// 慢的原生查询不能排队。
    pub fn request(&self, request: Request) -> bool {
        self.requests.try_send(request).is_ok()
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| t.is_finished())
    }

    /// 回收退出的线程句柄；dispatch 据此判断 worker 已死并 retire。
    pub fn take_finished(&mut self) -> Option<JoinHandle<()>> {
        if self.is_finished() {
            self.thread.take()
        } else {
            None
        }
    }

    /// 重启采样线程（worker 崩溃后的恢复路径）。
    pub fn respawn(
        &mut self,
        source: SourceKind,
        events: SyncSender<SamplingEvent>,
        reader: Reader,
    ) {
        *self = Worker::spawn(source, events, reader);
    }
}

fn run_worker(
    source: SourceKind,
    events: SyncSender<SamplingEvent>,
    requests: Receiver<Request>,
    reader: Reader,
) {
    while let Ok(request) = requests.recv() {
        let started = timestamp_ms();
        let reading = reader(&request.demand, started);
        let done = timestamp_ms();
        // Drop 在持有它的 worker 上进行，原生查询完成后才丢弃。
        // 永远不要从回调里取消网络订阅。
        let _ = events.send(SamplingEvent::Completed(
            Box::new(Completion {
                source,
                generation: request.generation,
                baseline_generation: request.baseline_generation,
                requested_at_ms: request.requested_at_ms,
                duration_ms: done.saturating_sub(started),
            }),
        ));
        let _ = reading;
    }
}
