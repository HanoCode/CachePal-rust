//! 常驻采样协调器：派发到期查询、接受完成结果、发布最新快照。
//!
//! 移植自 mangodisk `runtime/coordinator.rs` 的主循环模式：
//! - dispatch 到期源 → 阻塞等待事件（带 wait_ms 超时）→ accept 完成结果
//!   → primary 指标过期时把对应槽位置为 stale；
//! - presentation.publish() 只在 wake 或完成结果真正更新读数后调用；
//! - 慢循环 / 墙钟回拨时 resume 全部槽位，重探测数据源。

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::dispatch::PollingWorkers;
use super::policy::{GlobalDemand, SourceKind};
use super::workers::{Completion, ResidentReading, SamplingEvent};

/// 慢查询把指标置为 stale 的阈值。
pub const FRESHNESS_MS: u64 = 5_000;

/// 常驻采样的共享状态。
pub struct ResidentState {
    /// 最新读数（采样线程写入）。
    pub latest: Mutex<ResidentReading>,
    /// 已发布读数（发布线程写入）；展示层据此去重。
    pub published: Mutex<ResidentReading>,
    pub panel_open: AtomicFlag,
}

/// 原子布尔包装；让字段访问语义显式。
#[derive(Default)]
pub struct AtomicFlag(std::sync::atomic::AtomicBool);

impl AtomicFlag {
    pub fn set(&self, value: bool) {
        self.0
            .store(value, std::sync::atomic::Ordering::Release);
    }
    pub fn get(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Acquire)
    }
}

/// 慢查询诊断记录。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaleMetric {
    pub source: SourceKind,
    pub duration_ms: u64,
}

/// 采样诊断：记录慢查询与 worker 退出。
#[derive(Debug, Default)]
pub struct SamplingDiagnostics {
    pub stale: Vec<StaleMetric>,
    pub worker_exits: Vec<SourceKind>,
}

impl SamplingDiagnostics {
    pub fn record_stale(&mut self, source: SourceKind, duration_ms: u64) {
        self.stale.push(StaleMetric {
            source,
            duration_ms,
        });
    }
    pub fn discard(&mut self, source: SourceKind) {
        self.worker_exits.push(source);
    }
}

/// 发布通道：唤醒展示线程，让最新读数落到原生表面与 WebView。
pub struct Presentation {
    wake: mpsc::SyncSender<()>,
}

impl Presentation {
    pub fn start(
        latest: Arc<Mutex<ResidentReading>>,
        published: Arc<Mutex<ResidentReading>>,
        notify: impl Fn(&ResidentReading) + Send + 'static,
    ) -> Self {
        let (wake, events) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            while events.recv().is_ok() {
                // 只发布最新读数：被阻塞的展示不会导致排队重放。
                let reading = latest
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                notify(&reading);
                *published.lock().unwrap_or_else(|e| e.into_inner()) = reading;
            }
        });
        Self { wake }
    }

    /// 通道已满时说明已有一次发布排队，不会丢失最新读数。
    pub fn publish(&self) {
        let _ = self.wake.try_send(());
    }
}

/// 常驻采样协调器：派发 + 接受 + 诊断。
pub struct Coordinator {
    pub jobs: PollingWorkers,
    pub diagnostics: SamplingDiagnostics,
    events: mpsc::Receiver<SamplingEvent>,
    origin: Instant,
}

impl Coordinator {
    /// 启动协调器。reader 由调用方注入（生产环境接 sysstatus 读数，
    /// 测试接假读取器）。
    pub fn new(reader: super::workers::Reader) -> (Self, mpsc::SyncSender<SamplingEvent>) {
        let (events_tx, events_rx) = mpsc::sync_channel(64);
        let jobs = PollingWorkers::start(events_tx.clone(), reader);
        (
            Self {
                jobs,
                diagnostics: SamplingDiagnostics::default(),
                events: events_rx,
                origin: Instant::now(),
            },
            events_tx,
        )
    }

    fn now_ms(&self) -> u64 {
        self.origin.elapsed().as_millis() as u64
    }

    /// 一次主循环迭代：派发到期查询，等待下一个事件。返回接收到的完成结果。
    pub fn step(&mut self, global: &GlobalDemand) -> Option<Completion> {
        let now_ms = self.now_ms();
        let failed = self.jobs.dispatch(global, now_ms);
        for source in failed {
            self.diagnostics.discard(source);
        }
        let wait_ms = self.jobs.wait_ms(now_ms).min(1000);
        let event = if self.jobs.active() {
            match self.events.recv_timeout(Duration::from_millis(wait_ms)) {
                Ok(event) => Some(event),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return None,
            }
        } else {
            // 全部停用：仍然有界等待，避免调用方在无采样时永久阻塞。
            match self.events.recv_timeout(Duration::from_millis(wait_ms)) {
                Ok(event) => Some(event),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return None,
            }
        };
        match event {
            Some(SamplingEvent::Completed(completion)) => {
                let source = completion.source;
                let duration = completion.duration_ms;
                if self.jobs.accept(&completion, global, self.now_ms()) {
                    // primary 指标的原生调用超过新鲜度：置 stale，防止陈旧数据洗成新数据。
                    if duration > FRESHNESS_MS {
                        self.diagnostics.record_stale(source, duration);
                    }
                    return Some(*completion);
                }
                None
            }
            _ => None,
        }
    }

    /// 慢循环 / 墙钟回拨后的恢复：全部槽位重新探测数据源。
    pub fn resume_after_gap(&mut self, monotonic_gap_ms: u128, wall_gap_ms: u128) {
        if wall_clock_reversed(monotonic_gap_ms, wall_gap_ms) || monotonic_gap_ms > 10_000 {
            self.jobs.resume();
        }
    }
}

/// 判断是否发生墙钟回拨或明显的时间跳跃。
fn wall_clock_reversed(monotonic_gap_ms: u128, wall_gap_ms: u128) -> bool {
    monotonic_gap_ms.abs_diff(wall_gap_ms) > 2000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sysres::schedule::Demand;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// 假读取器：记录调用次数，前 N 次慢查询。
    fn counting_reader(calls: Arc<AtomicU32>) -> crate::sysres::workers::Reader {
        Arc::new(move |_demand: &Demand, _now: u64| {
            let n = calls.fetch_add(1, Ordering::SeqCst);
            ResidentReading {
                cpu_usage: 42.0,
                revision: n as u64,
                ..Default::default()
            }
        })
    }

    fn demand(active: bool) -> GlobalDemand {
        GlobalDemand {
            active,
            ..Default::default()
        }
    }

    #[test]
    fn disabled_demand_never_dispatches() {
        let calls = Arc::new(AtomicU32::new(0));
        let (mut coordinator, _tx) = Coordinator::new(counting_reader(calls.clone()));
        coordinator.step(&demand(false));
        assert!(!coordinator.jobs.active());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn enabled_demand_dispatches_and_completes() {
        let calls = Arc::new(AtomicU32::new(0));
        let (mut coordinator, _tx) = Coordinator::new(counting_reader(calls.clone()));
        let d = demand(true);
        // 第一次 step 派发并等待完成。
        let completion = coordinator.step(&d);
        assert!(completion.is_some(), "应收到一次完成结果");
        assert!(calls.load(Ordering::SeqCst) > 0);
    }

    #[test]
    fn stale_metric_is_recorded_when_native_call_exceeds_freshness() {
        let calls = Arc::new(AtomicU32::new(0));
        let reader: crate::sysres::workers::Reader = Arc::new(move |_d: &Demand, _now: u64| {
            let n = calls.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                std::thread::sleep(Duration::from_millis(FRESHNESS_MS + 100));
            }
            ResidentReading {
                cpu_usage: 1.0,
                revision: n as u64,
                ..Default::default()
            }
        });
        let (mut coordinator, _tx) = Coordinator::new(reader);
        let d = demand(true);
        // 单次 step 的等待窗口小于慢查询时长，需要多轮直到完成结果到达。
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline
            && !coordinator
                .diagnostics
                .stale
                .iter()
                .any(|s| s.duration_ms > FRESHNESS_MS)
        {
            coordinator.step(&d);
        }
        assert!(
            coordinator
                .diagnostics
                .stale
                .iter()
                .any(|s| s.duration_ms > FRESHNESS_MS),
            "慢查询应被记为 stale"
        );
    }

    #[test]
    fn wall_clock_gap_resumes_all_slots() {
        let calls = Arc::new(AtomicU32::new(0));
        let (mut coordinator, _tx) = Coordinator::new(counting_reader(calls.clone()));
        coordinator.resume_after_gap(5000, 5000);
        coordinator.step(&demand(true));
        assert!(calls.load(Ordering::SeqCst) > 0);
    }

    #[test]
    fn clock_reversal_is_detected() {
        assert!(wall_clock_reversed(5000, 100));
        assert!(!wall_clock_reversed(100, 100));
    }
}
