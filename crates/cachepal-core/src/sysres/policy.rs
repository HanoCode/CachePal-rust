//! 需求登记：桌面任务身份与需求投影。
//!
//! 移植自 mangodisk `sampling_policy.rs`：每个采样源独立登记需求，
//! 打开详情不会使在途的温度/电池查询失效。

use super::schedule::Demand;

/// 采样源身份；每个源拥有独立的 worker 与槽位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Cpu,
    Memory,
    Network,
    Disk,
    DiskIo,
    Battery,
}

impl SourceKind {
    /// 全部轮询源；顺序即派发顺序。
    pub const WORKERS: [Self; 6] = [
        Self::Cpu,
        Self::Memory,
        Self::Network,
        Self::Disk,
        Self::DiskIo,
        Self::Battery,
    ];

    /// 所属指标轴（用于历史曲线分组）。
    pub fn metric(self) -> &'static str {
        match self {
            Self::Cpu | Self::Battery => "cpu",
            Self::Memory => "memory",
            Self::Network => "network",
            Self::Disk | Self::DiskIo => "disk",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::Network => "network",
            Self::Disk => "disk",
            Self::DiskIo => "disk_io",
            Self::Battery => "battery",
        }
    }
}

/// 全局采样需求：由面板可见性、详情页选择与设置派生。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalDemand {
    /// 常驻监控总开关。
    pub active: bool,
    /// 详情面板打开（提高频率、启用 detailed 投影）。
    pub detailed: bool,
    /// 需要电池信息。
    pub battery: bool,
    /// 需要磁盘 I/O 计数。
    pub disk_io: bool,
    /// 选中的磁盘标识；变更即更换所有权。
    pub selection: Option<String>,
}

impl GlobalDemand {
    /// 每个源把全局需求投影为只含自己字段的需求。
    /// 打开频率详情不能使在途的温度/电池查询失效。
    pub fn project(&self, source: SourceKind) -> Demand {
        let base = Demand {
            active: self.active,
            detailed: self.detailed,
            battery: self.battery && matches!(source, SourceKind::Battery),
            disk_io: self.disk_io && matches!(source, SourceKind::DiskIo),
            // 只有磁盘源持有选择权；其它源的需求与选择无关。
            selection: matches!(source, SourceKind::Disk | SourceKind::DiskIo)
                .then(|| self.selection.clone())
                .flatten(),
            ..Demand::default()
        };
        match source {
            SourceKind::Battery => Demand {
                // 电池详情才需要 prepare；常驻只要活跃读数。
                prepare_battery: self.detailed,
                ..base
            },
            SourceKind::Disk => Demand {
                // 容量目录独立于 I/O 计数需求。
                catalogue_only: !self.disk_io && self.active,
                ..base
            },
            _ => base,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_frequency_details_does_not_invalidate_temperature() {
        let demand = GlobalDemand {
            active: true,
            detailed: false,
            ..Default::default()
        };
        let before = demand.project(SourceKind::Cpu);
        let opened = GlobalDemand {
            active: true,
            detailed: true,
            ..Default::default()
        };
        let after = opened.project(SourceKind::Cpu);
        // detailed 变化不改变 active/selection，因此基线保持。
        assert_eq!(before.active, after.active);
        assert_ne!(before.detailed, after.detailed);
    }

    #[test]
    fn selection_change_only_affects_disk_ownership() {
        let demand = GlobalDemand {
            active: true,
            selection: Some("disk0".into()),
            ..Default::default()
        };
        let cpu_before = demand.project(SourceKind::Cpu);
        let changed = GlobalDemand {
            active: true,
            selection: Some("disk1".into()),
            ..Default::default()
        };
        let cpu_after = changed.project(SourceKind::Cpu);
        // CPU 源不持有磁盘所有权，需求不变。
        assert_eq!(cpu_before, cpu_after);
        let disk_before = demand.project(SourceKind::Disk);
        let disk_after = changed.project(SourceKind::Disk);
        assert_ne!(disk_before.selection, disk_after.selection);
    }
}
