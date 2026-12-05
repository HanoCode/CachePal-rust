//! 有界派发：更新需求、检测 worker 退出、按代际接受完成结果。
//!
//! 移植自 CachePal `sampling_dispatch.rs`：
//! - dispatch：更新需求 → 检查线程退出（retire + 延迟 30s 重启）→ 到期采样；
//! - accept：完成结果按 generation 校验；接受后按源自身间隔推迟下一次，
//!   慢原生操作不会导致追帧式重复采样。

use std::sync::mpsc::SyncSender;

use super::policy::{GlobalDemand, SourceKind};
use super::schedule::{Demand, SamplingSlot};
use super::workers::{Completion, Request, SamplingEvent, Worker, interval_ms};

/// worker 崩溃后的重启延迟。
const RESTART_DELAY_MS: u64 = 30_000;

struct WorkerSlot {
    source: SourceKind,
    worker: Worker,
    slot: SamplingSlot,
    closed_until_ms: Option<u64>,
}

pub struct PollingWorkers {
    workers: Vec<WorkerSlot>,
    events: SyncSender<SamplingEvent>,
    reader: super::workers::Reader,
}

impl PollingWorkers {
    pub fn start(events: SyncSender<SamplingEvent>, reader: super::workers::Reader) -> Self {
        let workers = SourceKind::WORKERS
            .into_iter()
            .map(|source| {
                let worker = Worker::spawn(source, events.clone(), reader.clone());
                WorkerSlot {
                    source,
                    worker,
                    slot: SamplingSlot::default(),
                    closed_until_ms: None,
                }
            })
            .collect();
        Self {
            workers,
            events,
            reader,
        }
    }

    /// 更新需求并派发到期采样。返回本轮派发的源。
    pub fn dispatch(&mut self, global: &GlobalDemand, now_ms: u64) -> Vec<SourceKind> {
        let mut dispatched = Vec::new();
        for ws in &mut self.workers {
            let demand = global.project(ws.source);
            update_slot(ws, &demand);
            // 线程退出：retire 并延迟重启，避免快速失败循环。
            if ws.closed_until_ms.is_none() && ws.worker.is_finished() {
                ws.worker.take_finished();
                ws.slot.retire();
                ws.closed_until_ms = Some(now_ms.saturating_add(RESTART_DELAY_MS));
                continue;
            }
            // 重启延迟到期：重新派生线程并 resume。
            if let Some(until) = ws.closed_until_ms {
                if !ws.slot.demand.active || now_ms < until {
                    continue;
                }
                ws.worker
                    .respawn(ws.source, self.events.clone(), self.reader.clone());
                ws.closed_until_ms = None;
                ws.slot.resume();
                continue;
            }
            let interval = interval_ms(ws.source, &ws.slot.demand);
            if let Some(generation) = ws.slot.begin(now_ms, interval) {
                let request = Request {
                    generation,
                    baseline_generation: ws.slot.baseline_generation(),
                    requested_at_ms: now_ms,
                    demand: ws.slot.demand.clone(),
                };
                if ws.worker.request(request) {
                    dispatched.push(ws.source);
                } else {
                    // 通道满：查询仍在途。归还 generation 让完成回调处理。
                    ws.slot.retire();
                }
            }
        }
        dispatched
    }

    /// 接受一个完成结果。返回 true 表示结果被接受（generation 匹配且 active）。
    pub fn accept(&mut self, completion: &Completion, global: &GlobalDemand, now_ms: u64) -> bool {
        let Some(ws) = self
            .workers
            .iter_mut()
            .find(|w| w.source == completion.source)
        else {
            return false;
        };
        update_slot(ws, &global.project(ws.source));
        let accepted = ws.slot.complete(completion.generation);
        if accepted {
            // Completion 间隔不会跑在源自身缓存期限之前，
            // 也不会在慢原生操作后重放过期工作。
            ws.slot
                .postpone_after(now_ms, interval_ms(ws.source, &ws.slot.demand));
        }
        accepted
    }

    /// 详情打开后的立即采样。
    pub fn request_now(&mut self, source: SourceKind) {
        if let Some(ws) = self.workers.iter_mut().find(|w| w.source == source) {
            ws.slot.request_now();
        }
    }

    pub fn resume(&mut self) {
        for ws in &mut self.workers {
            ws.slot.resume();
            if ws.closed_until_ms.is_some() {
                ws.closed_until_ms = Some(0);
            }
        }
    }

    pub fn active(&self) -> bool {
        self.workers.iter().any(|w| w.slot.demand.active)
    }

    /// 睡到下一个到期查询；每秒最多醒来一次做新鲜度检查。
    pub fn wait_ms(&self, now_ms: u64) -> u64 {
        self.workers
            .iter()
            .map(|ws| {
                ws.closed_until_ms
                    .filter(|_| ws.slot.demand.active)
                    .map_or_else(
                        || ws.slot.wait_ms(now_ms),
                        |until| until.saturating_sub(now_ms).clamp(1, 1000),
                    )
            })
            .min()
            .unwrap_or(1000)
    }
}

fn update_slot(ws: &mut WorkerSlot, demand: &Demand) {
    // 选择变化不需要清理缓存：reader 按需读取。
    let _ = ws;
    ws.slot.update(demand.clone());
}
