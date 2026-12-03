//! 系统状态的只读采样。
//!
//! 读数来自真实系统接口；读不到时保持零值 / -1 / None，前端显示「不可用」，
//! 禁止伪造数值。健康分是只读派生指标，不参与清理决策。
//!
//! 平台实现说明：macOS 上优先用 `vm_stat` / `sysctl` / `ioreg` 等系统工具读数，
//! 不做私有 IOKit 绑定（与 Go 版的私有框架调用存在实现差异，已在
//! 《复刻差异说明》登记）。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, UNIX_EPOCH};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStatus {
    pub total: u64,
    pub used: u64,
    pub app: u64,
    pub wired: u64,
    pub compressed: u64,
    pub cached: u64,
    /// 1 正常，2 警告，4 严重；未知按 1。
    pub pressure: u64,
    #[serde(rename = "swapUsed")]
    pub swap_used: u64,
    #[serde(rename = "swapTotal")]
    pub swap_total: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuStatus {
    pub usage: f64,
    pub load1: f64,
    pub load5: f64,
    pub load15: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryStatus {
    pub percent: i64,
    pub charging: bool,
    pub full: bool,
    pub plugged: bool,
    pub cycles: i64,
    #[serde(rename = "maxCapacity")]
    pub max_capacity: i64,
    pub condition: String,
    pub temperature: f64,
    #[serde(rename = "adapterWatts")]
    pub adapter_watts: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskStat {
    pub total: i64,
    pub used: i64,
    pub free: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SsdInfo {
    pub model: String,
    pub capacity: u64,
    pub smart: bool,
    pub warning: i64,
    #[serde(rename = "tempC")]
    pub temp_c: i64,
    pub spare: i64,
    pub used: i64,
    pub written: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayInfo {
    pub id: u32,
    pub name: String,
    pub builtin: bool,
    pub width: i64,
    pub height: i64,
    pub hz: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineSample {
    pub thermal: i64,
    #[serde(rename = "chipTemp")]
    pub chip_temp: f64,
    #[serde(rename = "fanCount")]
    pub fan_count: i64,
    pub fans: Vec<i64>,
    pub power: f64,
    #[serde(rename = "perfCpu")]
    pub perf_cpu: f64,
    #[serde(rename = "effCpu")]
    pub eff_cpu: f64,
    pub gpu: f64,
    #[serde(rename = "gpuMemory")]
    pub gpu_memory: u64,
    #[serde(rename = "diskRead")]
    pub disk_read: f64,
    #[serde(rename = "diskWrite")]
    pub disk_write: f64,
    #[serde(rename = "diskTemp")]
    pub disk_temp: f64,
    #[serde(rename = "netDown")]
    pub net_down: f64,
    #[serde(rename = "netUp")]
    pub net_up: f64,
    #[serde(rename = "netKind")]
    pub net_kind: String,
    #[serde(rename = "displaySig")]
    pub display_sig: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineInfo {
    pub name: String,
    pub model: String,
    pub cpu: String,
    #[serde(rename = "cpuCores")]
    pub cpu_cores: i64,
    #[serde(rename = "cpuThreads")]
    pub cpu_threads: i64,
    pub memory: u64,
    pub os: String,
    #[serde(rename = "osVersion")]
    pub os_version: String,
    pub arch: String,
    #[serde(rename = "uptimeSeconds")]
    pub uptime_seconds: i64,
    #[serde(rename = "hostName")]
    pub host_name: String,
    #[serde(rename = "diskTotal")]
    pub disk_total: i64,
    #[serde(rename = "diskFree")]
    pub disk_free: i64,
    #[serde(rename = "smartStatus")]
    pub smart_status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub memory: MemoryStatus,
    pub cpu: CpuStatus,
    pub disk: DiskStat,
    pub battery: Option<BatteryStatus>,
    pub machine: Option<MachineSample>,
    /// 0–100 的健康分；未知指标按满分处理。
    pub health: i64,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// 按 CPU、内存压力、磁盘余量、电池健康与 SMART 告警计算健康分。
/// 任何一项取不到时不扣分。
pub fn health_score(s: &Sample, ssd: Option<&SsdInfo>) -> i64 {
    let mut score: i64 = 100;
    if s.cpu.usage > 85.0 {
        score -= 15;
    } else if s.cpu.usage > 65.0 {
        score -= 8;
    }
    if s.memory.total > 0 {
        if s.memory.pressure >= 4 {
            score -= 20;
        } else if s.memory.pressure == 2 {
            score -= 10;
        } else {
            let used = s.memory.used as f64 / s.memory.total as f64;
            if used > 0.9 {
                score -= 15;
            } else if used > 0.75 {
                score -= 8;
            }
        }
    }
    if s.disk.total > 0 {
        let free = s.disk.free as f64 / s.disk.total as f64;
        if free < 0.05 {
            score -= 25;
        } else if free < 0.15 {
            score -= 12;
        }
    }
    if let Some(b) = &s.battery {
        if b.max_capacity > 0 && b.max_capacity < 80 {
            score -= 10;
        }
        if b.cycles > 500 {
            score -= 5;
        }
    }
    if let Some(d) = ssd {
        if d.warning > 0 {
            score -= 10;
        }
        if d.temp_c > 60 {
            score -= 5;
        }
    }
    score.max(0)
}

fn run_tool(name: &str, args: &[&str]) -> Option<String> {
    for base in ["/usr/bin", "/bin", "/usr/sbin", "/sbin"] {
        let p = format!("{base}/{name}");
        if std::path::Path::new(&p).is_file() {
            let out = std::process::Command::new(p).args(args).output().ok()?;
            if !out.status.success() {
                return None;
            }
            return Some(String::from_utf8_lossy(&out.stdout).into_owned());
        }
    }
    None
}

/// 读取内存分布（macOS `vm_stat` + `sysctl`）。
pub fn read_memory() -> MemoryStatus {
    let mut m = MemoryStatus {
        pressure: 1,
        ..MemoryStatus::default()
    };
    let Some(total) = run_tool("sysctl", &["-n", "hw.memsize"]) else {
        return m;
    };
    m.total = total.trim().parse().unwrap_or(0);
    let Some(stat) = run_tool("vm_stat", &[]) else {
        return m;
    };
    let mut page_size: u64 = 4096;
    let mut values: HashMap<String, u64> = HashMap::new();
    for line in stat.lines() {
        if let Some(rest) = line.strip_prefix("Mach Virtual Memory Statistics:") {
            let _ = rest;
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().trim_end_matches('.').to_ascii_lowercase();
            let num: u64 = v
                .trim()
                .trim_end_matches('.')
                .chars()
                .filter(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or(0);
            if key == "page size of" {
                page_size = num.max(1);
            }
            values.insert(key, num);
        }
    }
    let page = |k: &str| values.get(k).copied().unwrap_or(0) * page_size;
    m.wired = page("pages wired down");
    m.compressed = page("pages occupied by compressor");
    m.app = page("pages occupied by application");
    m.cached = page("file-backed pages");
    m.used = m.wired + m.compressed + m.app;
    if let Some(swap) = run_tool("sysctl", &["-n", "vm.swapusage"]) {
        // "total = 2048.00M  used = 512.00M  free = ..."
        for part in swap.split_whitespace() {
            if let Some(v) = part.strip_prefix("total")
                && let Ok(n) = v.trim_start_matches("= ").trim_end_matches('M').parse::<f64>()
            {
                m.swap_total = (n * 1024.0 * 1024.0) as u64;
            }
            if let Some(v) = part.strip_prefix("used")
                && let Ok(n) = v.trim_start_matches("= ").trim_end_matches('M').parse::<f64>()
            {
                m.swap_used = (n * 1024.0 * 1024.0) as u64;
            }
        }
    }
    // 内存压力：系统报告时用系统值，否则按已用比例推导。
    if let Some(p) = run_tool("sysctl", &["-n", "kern.memorystatus_vm_pressure_level"]) {
        let level = p.trim().to_ascii_lowercase();
        m.pressure = match level.as_str() {
            "normal" => 1,
            "warn" | "warning" => 2,
            "critical" => 4,
            _ => 1,
        };
    } else if m.total > 0 {
        let ratio = m.used as f64 / m.total as f64;
        m.pressure = if ratio > 0.9 {
            4
        } else if ratio > 0.75 {
            2
        } else {
            1
        };
    }
    m
}

/// 读取 CPU 使用率与负载（`ps` 汇总 + `sysctl` 负载）。
pub fn read_cpu() -> CpuStatus {
    let mut c = CpuStatus::default();
    if let Some(out) = run_tool("ps", &["-A", "-o", "%cpu"]) {
        let mut sum = 0.0f64;
        let mut count = 0usize;
        for line in out.lines().skip(1) {
            if let Ok(v) = line.trim().parse::<f64>() {
                sum += v;
                count += 1;
            }
        }
        if count > 0 {
            c.usage = clamp_pct(sum / count as f64);
        }
    }
    if let Some(out) = run_tool("sysctl", &["-n", "vm.loadavg"]) {
        let parts: Vec<f64> = out
            .split_whitespace()
            .filter_map(|s| s.trim_end_matches(',').parse().ok())
            .collect();
        if parts.len() >= 3 {
            c.load1 = parts[0];
            c.load5 = parts[1];
            c.load15 = parts[2];
        }
    }
    c
}

/// 读取启动盘容量快照。
pub fn read_disk(root: &str) -> DiskStat {
    let mut d = DiskStat::default();
    let Some(out) = run_tool("df", &["-k", root]) else {
        return d;
    };
    let Some(line) = out.lines().nth(1) else {
        return d;
    };
    let fields: Vec<&str> = line.split_whitespace().collect();
    if fields.len() < 4 {
        return d;
    }
    let kb = |s: &str| s.parse::<i64>().unwrap_or(0) * 1024;
    d.total = kb(fields[1]);
    d.used = kb(fields[2]);
    d.free = kb(fields[3]);
    d
}

/// 读取电池信息（`pmset -g batt`）；无电池时返回 None。
pub fn read_battery() -> Option<BatteryStatus> {
    let out = run_tool("pmset", &["-g", "batt"])?;
    if !out.contains("Battery") {
        return None;
    }
    let mut b = BatteryStatus::default();
    for line in out.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Current charge") {
            let pct: i64 = rest
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or(0);
            b.percent = pct;
            b.charging = line.contains("charging");
            b.full = line.contains("charged");
        }
        if line.starts_with("AC Power") {
            b.plugged = line.contains("AC Power");
        }
    }
    Some(b)
}

/// 读取机器信息（sysctl / uname）。
pub fn read_machine_info() -> MachineInfo {
    let mut info = MachineInfo::default();
    let sysctl = |key: &str| run_tool("sysctl", &["-n", key]).map(|v| v.trim().to_string());
    info.model = sysctl("hw.model").unwrap_or_default();
    info.cpu = sysctl("machdep.cpu.brand_string")
        .or_else(|| sysctl("hw.model"))
        .unwrap_or_default();
    info.cpu_cores = sysctl("hw.physicalcpu")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    info.cpu_threads = sysctl("hw.logicalcpu")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    info.memory = sysctl("hw.memsize")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    info.os = std::env::consts::OS.to_string();
    info.arch = std::env::consts::ARCH.to_string();
    info.os_version = sysctl("kern.osproductversion").unwrap_or_default();
    info.host_name = sysctl("kern.hostname").unwrap_or_default();
    if let Some(up) = run_tool("uptime", &[]) {
        // "10:15  up 3 days, 4:05  2 users"
        if let Some(idx) = up.find("up ") {
            let rest = up[idx + 3..].split(",  ").next().unwrap_or("");
            info.uptime_seconds = parse_uptime(rest);
        }
    }
    let disk = read_disk("/");
    info.disk_total = disk.total;
    info.disk_free = disk.free;
    info.smart_status = "Unknown".into();
    info
}

fn parse_uptime(text: &str) -> i64 {
    let text = text.trim();
    let mut total = 0i64;
    let mut parts = text.split_whitespace();
    while let Some(p) = parts.next() {
        if let Some(days) = p.strip_suffix("days") {
            total += days.parse::<i64>().unwrap_or(0) * 86400;
            let _ = parts.next();
        } else if p.contains(':') {
            let mut seg = p.split(':');
            let h: i64 = seg.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            let mi: i64 = seg.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            total += h * 3600 + mi * 60;
        }
    }
    total
}

fn clamp_pct(v: f64) -> f64 {
    v.clamp(0.0, 100.0)
}

/// 一次完整读数，供首页与菜单栏共用。
pub fn read_sample() -> Sample {
    let memory = read_memory();
    let cpu = read_cpu();
    let disk = read_disk("/");
    let battery = read_battery();
    let machine = Some(new_machine_sample());
    let mut sample = Sample {
        memory,
        cpu,
        disk,
        battery,
        machine,
        health: 100,
        updated_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    };
    sample.health = health_score(&sample, None);
    sample
}

/// 机器级采样：读不到时保持 -1（不可用）。
pub fn new_machine_sample() -> MachineSample {
    MachineSample {
        thermal: -1,
        fan_count: -1,
        fans: Vec::new(),
        perf_cpu: -1.0,
        eff_cpu: -1.0,
        gpu: -1.0,
        disk_read: -1.0,
        disk_write: -1.0,
        net_down: -1.0,
        net_up: -1.0,
        ..MachineSample::default()
    }
}

/// 采样器：按固定间隔产出读数，供历史曲线使用。
pub struct Sampler {
    interval: Duration,
    history: Vec<Sample>,
    capacity: usize,
}

impl Sampler {
    pub fn new(interval: Duration, capacity: usize) -> Self {
        Self {
            interval,
            history: Vec::new(),
            capacity,
        }
    }

    /// 采一次读数并入历史；返回最新一条。
    pub fn tick(&mut self) -> Sample {
        let s = read_sample();
        self.history.push(s.clone());
        if self.history.len() > self.capacity {
            let over = self.history.len() - self.capacity;
            self.history.drain(0..over);
        }
        s
    }

    pub fn interval(&self) -> Duration {
        self.interval
    }

    pub fn history(&self) -> &[Sample] {
        &self.history
    }
}

/// 字节速率：倒退（设备消失）记为未知。
pub fn byte_rate(prev: u64, cur: u64, elapsed: Duration) -> f64 {
    if elapsed.is_zero() || cur < prev {
        return -1.0;
    }
    (cur - prev) as f64 / elapsed.as_secs_f64()
}

/// 当前时间戳（毫秒），供外部记录采样时刻。
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_score_deducts_by_severity() {
        let base = Sample {
            cpu: CpuStatus {
                usage: 10.0,
                ..CpuStatus::default()
            },
            memory: MemoryStatus {
                total: 16 * 1024 * 1024 * 1024,
                used: 4 * 1024 * 1024 * 1024,
                pressure: 1,
                ..MemoryStatus::default()
            },
            disk: DiskStat {
                total: 1024 * 1024 * 1024,
                free: 512 * 1024 * 1024,
                used: 512 * 1024 * 1024,
            },
            ..Sample::default()
        };
        assert_eq!(health_score(&base, None), 100);
        let mut busy = base.clone();
        busy.cpu.usage = 90.0;
        assert_eq!(health_score(&busy, None), 85);
        let mut mem = base.clone();
        mem.memory.pressure = 4;
        assert_eq!(health_score(&mem, None), 80);
        let mut disk = base.clone();
        disk.disk.free = 10 * 1024 * 1024;
        assert_eq!(health_score(&disk, None), 75);
        let ssd = SsdInfo {
            warning: 1,
            temp_c: 70,
            ..SsdInfo::default()
        };
        assert_eq!(health_score(&base, Some(&ssd)), 85);
    }

    #[test]
    fn unknown_metrics_do_not_penalize() {
        let s = Sample::default();
        assert_eq!(health_score(&s, None), 100);
    }

    #[test]
    fn byte_rate_handles_backwards_and_zero_elapsed() {
        assert_eq!(byte_rate(100, 200, Duration::from_secs(1)), 100.0);
        assert_eq!(byte_rate(200, 100, Duration::from_secs(1)), -1.0);
        assert_eq!(byte_rate(0, 100, Duration::ZERO), -1.0);
    }

    #[test]
    fn sample_has_health_and_timestamp() {
        let s = read_sample();
        assert!(s.health >= 0 && s.health <= 100);
        assert!(!s.updated_at.is_empty());
        // 读不到内存时保持零值，不伪造。
        if s.memory.total == 0 {
            assert_eq!(s.memory.used, 0);
        }
    }

    #[test]
    fn sampler_keeps_bounded_history() {
        let mut s = Sampler::new(Duration::from_secs(1), 2);
        s.tick();
        s.tick();
        s.tick();
        assert!(s.history().len() <= 2);
    }
}
