//! 确定性的需求登记与在途核算，被所有指标 worker 共享。
//!
//! 移植自 mangodisk `resident/sampling_schedule.rs`：
//! - update() 变更需求并递增 generation；细节可见性变化只换所有权（baseline），
//!   不重置原生计数源；
//! - begin()/complete() 保证同一槽位至多一个在途查询，旧结果永远无法覆盖
//!   新需求；
//! - request_now() 满足「打开详情立即采样」而不在慢查询后面排队。

/// 一次采样的需求投影；字段为 false 表示调用方对该信息不感兴趣。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Demand {
    pub active: bool,
    pub detailed: bool,
    pub frequency: bool,
    pub temperature: bool,
    pub battery: bool,
    pub prepare_battery: bool,
    pub disk_health: bool,
    pub disk_io: bool,
    pub system_power: bool,
    pub component_power: bool,
    pub fan_speed: bool,
    pub catalogue_only: bool,
    /// 选中的设备 / 适配器标识；变更即更换所有权。
    pub selection: Option<String>,
    /// 选中的温度设备；变更拒绝旧结果但不重置容量基线。
    pub temperature_device: Option<String>,
}

/// 单指标采样槽：generation 校验 + 在途互斥 + 节流。
#[derive(Debug, Default)]
pub struct SamplingSlot {
    pub demand: Demand,
    generation: u64,
    baseline_generation: u64,
    in_flight: Option<u64>,
    due_ms: u64,
}

impl SamplingSlot {
    /// 更新需求。所有权变化（active/selection/catalogue）会推进 baseline，
    /// 使旧计数源的结果失效但不重启计数器。
    pub fn update(&mut self, demand: Demand) -> bool {
        if self.demand == demand {
            return false;
        }
        if self.demand.active != demand.active
            || self.demand.selection != demand.selection
            || self.demand.catalogue_only != demand.catalogue_only
        {
            self.baseline_generation = self.baseline_generation.wrapping_add(1);
        }
        self.demand = demand;
        self.generation = self.generation.wrapping_add(1);
        self.due_ms = 0;
        // 旧任务保持 in_flight 直到真正退出。超时或换设备不能派生
        // 更多不可取消的原生查询。
        true
    }

    /// 重新启用：推进两个代际，保证计数源被重建。
    pub fn resume(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.baseline_generation = self.baseline_generation.wrapping_add(1);
        self.due_ms = 0;
    }

    /// 只有确认退出的线程才能放弃未完成的原生查询。
    pub fn retire(&mut self) {
        self.in_flight = None;
        self.resume();
    }

    pub fn baseline_generation(&self) -> u64 {
        self.baseline_generation
    }

    /// 到期且无在途任务时领取一个 generation；否则返回 None。
    pub fn begin(&mut self, now_ms: u64, interval_ms: u64) -> Option<u64> {
        if !self.demand.active || self.in_flight.is_some() || now_ms < self.due_ms {
            return None;
        }
        self.in_flight = Some(self.generation);
        self.due_ms = now_ms.saturating_add(interval_ms);
        Some(self.generation)
    }

    /// 基线采样之后提前安排一次有界的重试。
    pub fn retry_after(&mut self, now_ms: u64, delay_ms: u64) {
        self.due_ms = self.due_ms.min(now_ms.saturating_add(delay_ms));
    }

    /// 推迟下一次采样（用于长超时 / 原生缓存）。
    pub fn postpone_after(&mut self, now_ms: u64, delay_ms: u64) {
        self.due_ms = self.due_ms.max(now_ms.saturating_add(delay_ms));
    }

    /// 立即采样；在途任务已满足该请求时不再排队。
    pub fn request_now(&mut self) {
        if self.in_flight.is_none() {
            self.due_ms = 0;
        }
    }

    /// 睡到下一次到期查询，期间每秒醒来做新鲜度 / 外观检查。
    pub fn wait_ms(&self, now_ms: u64) -> u64 {
        if self.demand.active && self.in_flight.is_none() {
            self.due_ms.saturating_sub(now_ms).clamp(1, 1000)
        } else {
            1000
        }
    }

    /// 完成一次采样。返回 true 表示结果属于当前 generation 且仍然 active。
    pub fn complete(&mut self, generation: u64) -> bool {
        if self.in_flight != Some(generation) {
            return false;
        }
        self.in_flight = None;
        self.demand.active && generation == self.generation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demand(active: bool) -> Demand {
        Demand {
            active,
            ..Default::default()
        }
    }

    #[test]
    fn detail_changes_keep_counter_baseline_but_reject_old_results() {
        let mut slot = SamplingSlot::default();
        slot.update(demand(true));
        let baseline = slot.baseline_generation();
        let in_flight = slot.begin(1000, 2000).unwrap();
        slot.update(Demand {
            active: true,
            detailed: true,
            temperature: true,
            fan_speed: true,
            ..Default::default()
        });
        assert_eq!(slot.baseline_generation(), baseline);
        assert!(slot.begin(1001, 2000).is_none());
        assert!(
            !slot.complete(in_flight),
            "旧的详情结果不能替代新需求"
        );
        assert!(slot.begin(1001, 2000).is_some());
        slot.update(Demand {
            active: true,
            selection: Some("second-adapter".into()),
            ..Default::default()
        });
        assert_ne!(slot.baseline_generation(), baseline);
    }

    #[test]
    fn disable_reenable_primes_new_counter_source() {
        let mut slot = SamplingSlot::default();
        slot.update(demand(true));
        let first = slot.baseline_generation();
        slot.update(demand(false));
        assert_ne!(slot.baseline_generation(), first);
        let stopped = slot.baseline_generation();
        slot.update(demand(true));
        assert_ne!(slot.baseline_generation(), stopped);
    }

    #[test]
    fn opening_details_samples_now_without_queueing() {
        let mut slot = SamplingSlot::default();
        slot.update(demand(true));
        let first = slot.begin(0, 4000).unwrap();
        slot.request_now();
        assert!(slot.begin(500, 2000).is_none());
        assert!(slot.complete(first));
        assert!(slot.begin(500, 4000).is_none());
        slot.request_now();
        let opened = slot.begin(500, 2000).unwrap();
        assert!(slot.complete(opened));
        assert!(slot.begin(2499, 2000).is_none());
        assert!(slot.begin(2500, 2000).is_some());
    }

    #[test]
    fn baseline_retry_respects_delay_and_never_overlaps() {
        let mut slot = SamplingSlot::default();
        slot.update(demand(true));
        let token = slot.begin(0, 2000).unwrap();
        slot.retry_after(0, 250);
        assert!(slot.begin(250, 2000).is_none());
        assert!(slot.complete(token));
        assert!(slot.begin(249, 2000).is_none());
        assert!(slot.begin(250, 2000).is_some());
        slot.update(demand(false));
        assert!(slot.begin(5000, 2000).is_none());
    }

    #[test]
    fn disabling_drops_late_results() {
        let mut slot = SamplingSlot::default();
        slot.update(demand(true));
        let token = slot.begin(0, 1000).unwrap();
        assert!(slot.begin(60_000, 1000).is_none());
        slot.update(demand(false));
        assert!(!slot.complete(token));
        assert!(slot.begin(60_000, 1000).is_none());
        slot.update(demand(true));
        assert!(slot.begin(60_000, 1000).is_some());
    }

    #[test]
    fn changed_device_waits_and_wakes_preserve_cadence() {
        let mut slot = SamplingSlot::default();
        slot.update(Demand {
            active: true,
            selection: Some("one".into()),
            ..Default::default()
        });
        let first = slot.begin(0, 1000).unwrap();
        slot.update(Demand {
            active: true,
            selection: Some("two".into()),
            ..Default::default()
        });
        assert!(slot.begin(1000, 1000).is_none());
        assert!(!slot.complete(first));
        let second = slot.begin(1000, 1000).unwrap();
        assert!(slot.complete(second));
        for time in 1000..2000 {
            assert!(slot.begin(time, 1000).is_none());
        }
        assert!(slot.begin(2000, 1000).is_some());
    }

    #[test]
    fn temperature_device_change_rejects_old_results_but_keeps_baseline() {
        let mut slot = SamplingSlot::default();
        slot.update(demand(true));
        let baseline = slot.baseline_generation();
        let in_flight = slot.begin(1000, 30_000).unwrap();
        slot.update(Demand {
            active: true,
            temperature_device: Some("other-disk".into()),
            ..Default::default()
        });
        assert_eq!(slot.baseline_generation(), baseline);
        assert!(slot.begin(1001, 30_000).is_none());
        assert!(!slot.complete(in_flight));
        assert!(slot.begin(1002, 30_000).is_some());
    }
}
