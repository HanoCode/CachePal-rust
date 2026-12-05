//! 系统状态的只读采样。
//!
//! 读数来自真实系统接口；读不到时保持零值 / -1 / None，前端显示「不可用」，
//! 禁止伪造数值。健康分是只读派生指标，不参与清理决策。
//!
//! 平台实现说明：macOS 上优先用 `vm_stat` / `sysctl` / `ioreg` 等系统工具读数，
//! 不做私有 IOKit 绑定（与 Go 版的私有框架调用存在实现差异，已在
//! 《复刻差异说明》登记）。

use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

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
    #[serde(rename = "gpuName")]
    pub gpu_name: String,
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

/// 原生整机 VM 计数（macOS `host_statistics64`），单位字节。
///
/// 走 mach 调用而不是 `vm_stat` 子进程：概览页每 2 秒采一次，起进程本身就是
/// 启动期与运行期的开销来源。
#[cfg(target_os = "macos")]
fn read_vm_counters() -> Option<RawVmCounters> {
    use std::mem::MaybeUninit;
    static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
    unsafe extern "C" {
        fn mach_host_self() -> libc::mach_port_t;
    }
    // host 端口常驻复用；首次取用时 +1，不释放，进程期内有效。
    let host = *HOST.get_or_init(|| unsafe { mach_host_self() });
    let mut counters = MaybeUninit::<libc::vm_statistics64>::zeroed();
    let mut count = libc::HOST_VM_INFO64_COUNT;
    let status = unsafe {
        libc::host_statistics64(
            host,
            libc::HOST_VM_INFO64,
            counters.as_mut_ptr().cast(),
            &mut count,
        )
    };
    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if status != libc::KERN_SUCCESS || count != libc::HOST_VM_INFO64_COUNT || page_size <= 0 {
        return None;
    }
    let c = unsafe { counters.assume_init() };
    let page = |n: libc::natural_t| u64::from(n) * page_size as u64;
    Some(RawVmCounters {
        // 压缩器占用的页是已压缩的物理页；compressor_page_count 才是其原始大小，
        // 展示「压缩内存」用后者更贴近活动监视器。
        wired: page(c.wire_count),
        compressed: u64::from(c.compressor_page_count) * page_size as u64,
        active_anon: page(c.active_count),
        inactive_anon: page(c.inactive_count),
        file_backed: page(c.external_page_count),
        // speculative（推测预读）页已计入 free_count，无需单独相减。
        free: page(c.free_count),
    })
}

#[cfg(not(target_os = "macos"))]
fn read_vm_counters() -> Option<RawVmCounters> {
    None
}

#[derive(Debug, Clone, Copy, Default)]
struct RawVmCounters {
    wired: u64,
    compressed: u64,
    active_anon: u64,
    inactive_anon: u64,
    file_backed: u64,
    free: u64,
}

/// 原生内存压力级别：1 正常 / 2 警告 / 4 严重；读不到返回 None。
#[cfg(target_os = "macos")]
fn read_memory_pressure() -> Option<u64> {
    use std::ffi::CString;
    let name = match CString::new("kern.memorystatus_vm_pressure_level") {
        Ok(s) => s,
        Err(_) => return None,
    };
    let mut level: u32 = 0;
    let mut size = std::mem::size_of_val(&level);
    let status = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&mut level as *mut u32).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 || size != std::mem::size_of::<u32>() {
        return None;
    }
    // XNU 对外导出的只是 dispatch 标志位，不是内部 0–4 枚举。
    match level {
        1 => Some(1),
        2 => Some(2),
        4 => Some(4),
        _ => None,
    }
}

#[cfg(not(target_os = "macos"))]
fn read_memory_pressure() -> Option<u64> {
    None
}

/// 读取内存分布。
///
/// 「已用」按总量反推：`总量 − (空闲页 + 文件缓存页)`，即所有非文件支撑的物理页，
/// 包含 inactive 匿名页。只累加 wired+compressed+active 会漏掉大量仍在应用名下的
/// inactive 页，导致 16 GB 机器只报 2 GB 已用（约 13%）这种明显偏低的读数。
pub fn read_memory() -> MemoryStatus {
    let mut m = MemoryStatus {
        pressure: 1,
        ..MemoryStatus::default()
    };
    let Some(total) = run_tool("sysctl", &["-n", "hw.memsize"]) else {
        return m;
    };
    m.total = total.trim().parse().unwrap_or(0);

    if let Some(vm) = read_vm_counters() {
        m.wired = vm.wired;
        m.compressed = vm.compressed;
        m.app = vm.active_anon + vm.inactive_anon;
        m.cached = vm.file_backed;
        if m.total > 0 {
            let reclaimable = vm.free.saturating_add(vm.file_backed);
            m.used = m.total.saturating_sub(reclaimable).min(m.total);
        }
    } else {
        // 非 macOS 或 mach 调用失败：不伪造，保持 0。
        return m;
    }

    if let Some(swap) = run_tool("sysctl", &["-n", "vm.swapusage"]) {
        // "total = 2048.00M  used = 512.00M  free = ..."
        for part in swap.split_whitespace() {
            if let Some(v) = part.strip_prefix("total")
                && let Ok(n) = v
                    .trim_start_matches("= ")
                    .trim_end_matches('M')
                    .parse::<f64>()
            {
                m.swap_total = (n * 1024.0 * 1024.0) as u64;
            }
            if let Some(v) = part.strip_prefix("used")
                && let Ok(n) = v
                    .trim_start_matches("= ")
                    .trim_end_matches('M')
                    .parse::<f64>()
            {
                m.swap_used = (n * 1024.0 * 1024.0) as u64;
            }
        }
    }

    // 内存压力：读原生 dispatch 级别（1 正常 / 2 警告 / 4 严重），
    // 读不到时按已用比例推导。
    m.pressure = read_memory_pressure().unwrap_or_else(|| {
        if m.total == 0 {
            return 1;
        }
        let ratio = m.used as f64 / m.total as f64;
        if ratio > 0.9 {
            4
        } else if ratio > 0.75 {
            2
        } else {
            1
        }
    });
    m
}

/// 读取 CPU 使用率与负载（`ps` 汇总 + `sysctl` 负载）。
/// Mach 累计 CPU tick（user + system + nice = busy，idle 单独计）。
///
/// 这是整机口径：`host_statistics` 返回的是所有处理器的 tick 累加，
/// 因此 busy/(busy+idle) 直接就是整机利用率，不需要再除以核数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTicks {
    pub busy: u64,
    pub idle: u64,
}

/// 读一次累计 CPU tick。读不到时返回 None（上层保持「不可用」，不伪造 0）。
#[cfg(target_os = "macos")]
pub fn read_cpu_ticks() -> Option<CpuTicks> {
    use std::mem::MaybeUninit;
    unsafe extern "C" {
        fn mach_host_self() -> libc::mach_port_t;
        fn mach_port_deallocate(
            task: libc::mach_port_t,
            name: libc::mach_port_t,
        ) -> libc::kern_return_t;
        static mach_task_self_: libc::mach_port_t;
    }
    unsafe {
        let port = mach_host_self();
        // mach_host_self 会 +1 引用计数，用完必须释放，否则常驻采样会泄漏端口名。
        let mut value = MaybeUninit::<libc::host_cpu_load_info>::zeroed();
        let mut count = libc::HOST_CPU_LOAD_INFO_COUNT;
        let result = libc::host_statistics(
            port,
            libc::HOST_CPU_LOAD_INFO,
            value.as_mut_ptr().cast(),
            &mut count,
        );
        mach_port_deallocate(mach_task_self_, port);
        if result != libc::KERN_SUCCESS || count != libc::HOST_CPU_LOAD_INFO_COUNT {
            return None;
        }
        let ticks = value.assume_init().cpu_ticks;
        let tick = |state: i32| u64::from(ticks[state as usize]);
        Some(CpuTicks {
            busy: tick(libc::CPU_STATE_USER)
                + tick(libc::CPU_STATE_SYSTEM)
                + tick(libc::CPU_STATE_NICE),
            idle: tick(libc::CPU_STATE_IDLE),
        })
    }
}

#[cfg(not(target_os = "macos"))]
pub fn read_cpu_ticks() -> Option<CpuTicks> {
    None
}

/// 两个累计快照之间的整机 CPU 利用率百分比。
///
/// 首个快照没有基准，返回 None —— 调用方必须先缓存一次再差分，
/// 绝不能把未初始化区间当作 idle 发布成 0%。
pub fn cpu_usage_between(prev: CpuTicks, cur: CpuTicks) -> Option<f64> {
    let busy = cur.busy.checked_sub(prev.busy)?;
    let idle = cur.idle.checked_sub(prev.idle)?;
    let total = busy + idle;
    if total == 0 {
        return None;
    }
    Some(clamp_pct(busy as f64 / total as f64 * 100.0))
}

/// 上一次的 tick 快照。`read_cpu()` 被按 2 秒节奏调用，这里保留基准做差分；
/// 超过 [`CPU_BASELINE_TTL`] 的旧基准作废，避免休眠唤醒后拿到一段超长区间。
static CPU_BASELINE: OnceLock<Mutex<Option<(Instant, CpuTicks)>>> = OnceLock::new();
const CPU_BASELINE_TTL: Duration = Duration::from_secs(30);

fn sample_cpu_usage() -> Option<f64> {
    let cur = read_cpu_ticks()?;
    let now = Instant::now();
    let slot = CPU_BASELINE.get_or_init(Default::default);
    let mut guard = slot.lock().ok()?;
    let usage = guard.as_ref().and_then(|(at, prev)| {
        (now.duration_since(*at) <= CPU_BASELINE_TTL)
            .then(|| cpu_usage_between(*prev, cur))
            .flatten()
    });
    *guard = Some((now, cur));
    usage
}

/// 读负载均值（macOS: vm.loadavg；负载不是用量，只作参考展示）。
fn read_load() -> (f64, f64, f64) {
    let Some(out) = run_tool("sysctl", &["-n", "vm.loadavg"]) else {
        return (0.0, 0.0, 0.0);
    };
    let parts: Vec<f64> = out
        .split_whitespace()
        .filter_map(|s| s.trim_end_matches(',').parse().ok())
        .collect();
    if parts.len() >= 3 {
        (parts[0], parts[1], parts[2])
    } else {
        (0.0, 0.0, 0.0)
    }
}

pub fn read_cpu() -> CpuStatus {
    let (load1, load5, load15) = read_load();
    CpuStatus {
        // 首帧没有差分基准：usage 保持 0，但 load 已可用，
        // 下一次采样（常驻监控 2 秒后）就能给出真实整机利用率。
        usage: sample_cpu_usage().unwrap_or(0.0),
        load1,
        load5,
        load15,
    }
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
///
/// 硬件信息在一次运行内基本不变，但它要 fork 近十个子进程；概览页每 5 秒轮询，
/// 全量重读会持续产生子进程开销，因此这里做短 TTL 缓存。
pub fn read_machine_info() -> MachineInfo {
    static CACHE: OnceLock<Mutex<Option<(Instant, MachineInfo)>>> = OnceLock::new();
    const TTL: Duration = Duration::from_secs(60);

    let cache = CACHE.get_or_init(Default::default);
    if let Ok(guard) = cache.lock()
        && let Some((at, info)) = guard.as_ref()
        && at.elapsed() <= TTL
    {
        return info.clone();
    }
    let info = read_machine_info_uncached();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), info.clone()));
    }
    info
}

fn read_machine_info_uncached() -> MachineInfo {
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
    info.gpu_name = live_gpu_name();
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

/// 常驻采样写入的机器级实时读数缓存。读不到常驻采样时仍退回 -1 占位，不伪造。
static LIVE_MACHINE: OnceLock<Mutex<Option<(Instant, MachineSample)>>> = OnceLock::new();
static LIVE_GPU_NAME: OnceLock<Mutex<Option<(Instant, String)>>> = OnceLock::new();
const LIVE_MACHINE_TTL: Duration = Duration::from_secs(15);

fn live_machine() -> Option<MachineSample> {
    LIVE_MACHINE
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|guard| {
            guard
                .as_ref()
                .and_then(|(at, value)| (at.elapsed() <= LIVE_MACHINE_TTL).then(|| value.clone()))
        })
}

/// 由常驻采样器发布机器级实时读数；只接受新鲜值，过期自动失效。
pub fn publish_machine_sample(value: MachineSample) {
    if let Ok(mut guard) = LIVE_MACHINE.get_or_init(Default::default).lock() {
        *guard = Some((Instant::now(), value));
    }
}

/// 由常驻采样器发布 GPU 名称，供硬件信息只读展示。
pub fn publish_gpu_name(name: String) {
    if let Ok(mut guard) = LIVE_GPU_NAME.get_or_init(Default::default).lock() {
        *guard = Some((Instant::now(), name));
    }
}

fn live_gpu_name() -> String {
    LIVE_GPU_NAME
        .get_or_init(Default::default)
        .lock()
        .ok()
        .and_then(|guard| {
            guard
                .as_ref()
                .and_then(|(at, value)| (at.elapsed() <= LIVE_MACHINE_TTL).then(|| value.clone()))
        })
        .unwrap_or_default()
}

/// 一次完整读数，供首页与菜单栏共用。
pub fn read_sample() -> Sample {
    let memory = read_memory();
    let cpu = read_cpu();
    let disk = read_disk("/");
    let battery = read_battery();
    let machine = Some(live_machine().unwrap_or_else(new_machine_sample));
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

    #[test]
    fn published_machine_sample_is_used_and_gpu_name_is_exposed() {
        publish_gpu_name("Apple M1 Pro".into());
        let live = MachineSample {
            chip_temp: 51.0,
            gpu: 12.0,
            net_down: 2048.0,
            disk_read: 4096.0,
            ..new_machine_sample()
        };
        publish_machine_sample(live);
        let sample = read_sample();
        let machine = sample.machine.expect("machine sample must exist");
        assert_eq!(machine.chip_temp, 51.0);
        assert_eq!(machine.gpu, 12.0);
        assert_eq!(machine.net_down, 2048.0);
        assert_eq!(machine.disk_read, 4096.0);
        assert_eq!(read_machine_info().gpu_name, "Apple M1 Pro");
        // 清理缓存，避免污染同进程其它测试。
        *LIVE_MACHINE.get_or_init(Default::default).lock().unwrap() = None;
        *LIVE_GPU_NAME.get_or_init(Default::default).lock().unwrap() = None;
    }
}
