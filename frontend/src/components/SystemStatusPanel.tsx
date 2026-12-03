import { useEffect, useMemo, useState, type ReactNode } from "react";
import type {
  BatteryStatus,
  MachineInfo,
  MachineSample,
  Sample as SystemSample,
} from "../../bindings/github.com/HanoCode/CachePal/internal/core/sysstatus/models.js";
import { retainSystemStatus, useSystemStatusStore } from "@/stores/systemStatusStore";
import { UnderlineTabs } from "@/components/UnderlineTabs";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";

const TAB_KEYS = ["overview", "cpu", "gpu", "memory", "disk", "network", "power"] as const;
type BaseTabKey = (typeof TAB_KEYS)[number];
// schedule 为可选的「定时」标签：仅当调用方注入 scheduleContent 时追加在末尾。
type TabKey = BaseTabKey | "schedule";

const HISTORY_LIMIT = 40;
type HistoryKey = "cpu" | "gpu" | "temp" | "netDown" | "netUp" | "diskRead";
type History = Record<HistoryKey, number[]>;

const EMPTY_HISTORY: History = { cpu: [], gpu: [], temp: [], netDown: [], netUp: [], diskRead: [] };

/** 与菜单栏弹窗共用的采样钩子：后端每 2 秒给一次真实读数，前端不计算指标。 */
export function useSystemStatus() {
  const sample = useSystemStatusStore((s) => s.sample);
  const info = useSystemStatusStore((s) => s.info);
  useEffect(retainSystemStatus, []);

  return { sample, info };
}

function known(value: number | null | undefined): value is number {
  return typeof value === "number" && Number.isFinite(value) && value >= 0;
}

function fmtRate(bytesPerSecond: number | null | undefined): string {
  if (!known(bytesPerSecond)) return "—";
  if (bytesPerSecond >= 1_000_000_000) return `${(bytesPerSecond / 1_000_000_000).toFixed(1)} GB/s`;
  if (bytesPerSecond >= 1_000_000) return `${(bytesPerSecond / 1_000_000).toFixed(1)} MB/s`;
  if (bytesPerSecond >= 1_000) return `${(bytesPerSecond / 1_000).toFixed(1)} KB/s`;
  return `${Math.round(bytesPerSecond)} B/s`;
}

function fmtTemp(value: number | null | undefined): string {
  return known(value) && value > 0 ? `${value.toFixed(0)}` : "—";
}

function appendHistory(prev: History, sample: SystemSample | null): History {
  if (!sample) return prev;
  const push = (key: HistoryKey, value: number) => {
    const next = [...prev[key], value];
    if (next.length > HISTORY_LIMIT) next.shift();
    return next;
  };
  return {
    cpu: push("cpu", sample.cpu.usage),
    gpu: push("gpu", sample.machine?.gpu ?? -1),
    temp: push("temp", sample.machine?.chipTemp ?? 0),
    netDown: push("netDown", sample.machine?.netDown ?? -1),
    netUp: push("netUp", sample.machine?.netUp ?? -1),
    diskRead: push("diskRead", sample.machine?.diskRead ?? -1),
  };
}

/** 折线 / 面积图：只使用主题 token，深浅主题自动跟随。 */
function Sparkline({ values, height = 36 }: { values: number[]; height?: number }) {
  const usable = values.filter((v) => Number.isFinite(v) && v >= 0);
  if (usable.length < 2) {
    return <div className="w-full rounded-md bg-surface-2" style={{ height }} />;
  }
  const min = Math.min(...usable);
  const max = Math.max(...usable);
  const span = max - min || 1;
  const points = usable
    .map((v, i) => `${(i / (usable.length - 1)) * 100},${height - 2 - ((v - min) / span) * (height - 4)}`)
    .join(" ");
  return (
    <svg
      viewBox={`0 0 100 ${height}`}
      preserveAspectRatio="none"
      className="w-full"
      style={{ height }}
      aria-hidden="true"
    >
      <polygon points={`0,${height} ${points} 100,${height}`} fill="var(--accent-soft)" />
      <polyline
        points={points}
        fill="none"
        stroke="var(--accent)"
        strokeWidth="1.5"
        strokeLinejoin="round"
        vectorEffect="non-scaling-stroke"
      />
    </svg>
  );
}

function Meter({ percent }: { percent: number }) {
  const width = Math.max(0, Math.min(100, percent));
  return (
    <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-surface-2">
      <div
        className="h-full rounded-full bg-accent transition-[width] duration-500"
        style={{ width: `${width}%` }}
      />
    </div>
  );
}

function Card({
  title,
  value,
  unit,
  detail,
  children,
}: {
  title: string;
  value: string;
  unit?: string;
  detail?: string;
  children?: ReactNode;
}) {
  return (
    <article className="card min-w-0 rounded-xl border border-border p-3">
      <div className="flex items-baseline justify-between gap-2">
        <span className="truncate text-xs text-text-secondary">{title}</span>
        {detail && <span className="shrink-0 text-2xs text-text-muted">{detail}</span>}
      </div>
      <div className="tabular mt-1 flex items-baseline gap-1">
        <span className="text-2xl font-semibold leading-tight tracking-tight">{value}</span>
        {unit && <span className="text-xs text-text-secondary">{unit}</span>}
      </div>
      {children}
    </article>
  );
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-2 py-0.5 text-xs">
      <span className="truncate text-text-secondary">{label}</span>
      <span className="tabular shrink-0 font-medium">{value}</span>
    </div>
  );
}

function batteryState(battery: BatteryStatus | null, t: (key: string) => string): string {
  if (!battery) return "—";
  if (battery.full) return t("已充满");
  if (battery.charging) return t("充电中");
  if (battery.plugged) return t("已接通电源");
  return t("使用电池");
}

/** 概览资源卡：CPU / GPU / 内存 / 磁盘 / 网络 / 电池。首页与托盘复用同一组卡片。 */
export function SystemResourceCards({
  sample,
  info,
  compact = false,
}: {
  sample: SystemSample | null;
  info: MachineInfo | null;
  compact?: boolean;
}) {
  const t = useT();
  const [history, setHistory] = useState<History>(EMPTY_HISTORY);
  useEffect(() => {
    setHistory((prev) => appendHistory(prev, sample));
  }, [sample]);

  const machine: MachineSample | null = sample?.machine ?? null;
  const battery: BatteryStatus | null = sample?.battery ?? null;
  const coreText = info
    ? [info.model || info.modelId, info.perfCores + info.effCores > 0 ? `${info.perfCores + info.effCores} 核` : ""]
        .filter(Boolean)
        .join(" · ")
    : "";
  const sparkHeight = compact ? 28 : 44;

  return (
    <div className={`grid ${compact ? "grid-cols-2 gap-1.5" : "grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3"}`}>
      <Card title={t("CPU 利用率")} value={sample ? String(Math.round(sample.cpu.usage)) : "—"} unit="%" detail={coreText}>
        <Sparkline values={history.cpu} height={sparkHeight} />
      </Card>
      <Card title={t("GPU 利用率")} value={known(machine?.gpu) ? String(Math.round(machine!.gpu)) : "—"} unit="%">
        <Sparkline values={history.gpu} height={sparkHeight} />
      </Card>
      <Card
        title={t("内存占用")}
        value={known(sample?.memory.used) ? (sample!.memory.used / (1024 ** 3)).toFixed(1) : "—"}
        unit="GB"
        detail={known(sample?.memory.total) ? `/ ${(sample!.memory.total / (1024 ** 3)).toFixed(0)} GB` : undefined}
      >
        <Meter percent={sample?.memory.total ? (sample.memory.used / sample.memory.total) * 100 : 0} />
      </Card>
      <Card
        title={t("磁盘可用")}
        value={known(sample?.disk.free) ? (sample!.disk.free / (1024 ** 3)).toFixed(0) : "—"}
        unit="GB"
        detail={known(sample?.disk.total) ? `/ ${(sample!.disk.total / (1024 ** 3)).toFixed(0)} GB` : undefined}
      >
        <Meter percent={sample?.disk.total ? ((sample.disk.total - sample.disk.free) / sample.disk.total) * 100 : 0} />
      </Card>
      <Card title={t("网络下载")} value={fmtRate(machine?.netDown).split(" ")[0]} unit={fmtRate(machine?.netDown).split(" ")[1]}>
        <Sparkline values={history.netDown} height={sparkHeight} />
      </Card>
      <Card
        title={t("电池电量")}
        value={battery ? String(battery.percent) : "—"}
        unit="%"
        detail={batteryState(battery, t)}
      >
        <Meter percent={battery?.percent ?? 0} />
      </Card>
    </div>
  );
}

/**
 * 系统状态面板：7 个固定标签；调用方注入 scheduleContent 时在末尾追加「定时」标签
 * （托盘面板的定时清理设置入口）。compact 只在窄宽度下收紧间距，数据与配色完全一致。
 */
export function SystemStatusPanel({
  sample,
  info,
  compact = false,
  overviewExtra,
  scheduleContent,
}: {
  sample: SystemSample | null;
  info: MachineInfo | null;
  compact?: boolean;
  overviewExtra?: ReactNode;
  scheduleContent?: ReactNode;
}) {
  const t = useT();
  const [tab, setTab] = useState<TabKey>("overview");
  const [history, setHistory] = useState<History>(EMPTY_HISTORY);

  useEffect(() => {
    setHistory((prev) => appendHistory(prev, sample));
  }, [sample]);

  const labels: Record<BaseTabKey, string> = useMemo(
    () => ({
      overview: t("概览"),
      cpu: t("CPU"),
      gpu: t("GPU"),
      memory: t("内存"),
      disk: t("磁盘"),
      network: t("网络"),
      power: t("电源"),
    }),
    [t],
  );
  const tabItems = useMemo(() => {
    const items: { key: TabKey; label: string }[] = TAB_KEYS.map((key) => ({ key, label: labels[key] }));
    return scheduleContent ? [...items, { key: "schedule", label: t("定时") }] : items;
    // scheduleContent 仅决定是否追加「定时」标签，其内容变化无需重建选项。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [labels, t, Boolean(scheduleContent)]);

  const machine: MachineSample | null = sample?.machine ?? null;
  const battery: BatteryStatus | null = sample?.battery ?? null;
  const gap = compact ? "gap-1.5" : "gap-3";
  const grid = compact ? "grid-cols-2" : "grid-cols-1 sm:grid-cols-2 lg:grid-cols-3";
  const sparkHeight = compact ? 28 : 44;
  const coreText = info
    ? [info.model || info.modelId, info.perfCores + info.effCores > 0 ? `${info.perfCores + info.effCores} 核` : ""]
        .filter(Boolean)
        .join(" · ")
    : "";

  const content: Record<BaseTabKey, ReactNode> = {
    overview: <SystemResourceCards sample={sample} info={info} compact={compact} />,
    cpu: (
      <div className={`grid ${grid} ${gap}`}>
        <Card title={t("CPU 利用率")} value={sample ? String(Math.round(sample.cpu.usage)) : "—"} unit="%" detail={coreText}>
          <Sparkline values={history.cpu} height={sparkHeight} />
          {sample && <Meter percent={sample.cpu.usage} />}
        </Card>
        <Card title={t("CPU 温度")} value={fmtTemp(machine?.chipTemp)} unit="°C">
          <Sparkline values={history.temp} height={sparkHeight} />
        </Card>
        <div className="card min-w-0 rounded-xl border border-border p-3">
          <div className="text-xs text-text-secondary">{t("负载与核心")}</div>
          <div className="mt-1">
            <Row label={t("1 分钟负载")} value={sample ? sample.cpu.load1.toFixed(2) : "—"} />
            <Row label={t("5 分钟负载")} value={sample ? sample.cpu.load5.toFixed(2) : "—"} />
            <Row label={t("15 分钟负载")} value={sample ? sample.cpu.load15.toFixed(2) : "—"} />
            {known(machine?.perfCpu) && <Row label={t("性能核")} value={`${machine!.perfCpu.toFixed(0)}%`} />}
            {known(machine?.effCpu) && <Row label={t("能效核")} value={`${machine!.effCpu.toFixed(0)}%`} />}
            {info && info.perfCores + info.effCores > 0 && (
              <Row label={t("核心数")} value={`${info.perfCores + info.effCores}`} />
            )}
          </div>
        </div>
      </div>
    ),
    gpu: (
      <div className={`grid ${grid} ${gap}`}>
        <Card title={t("GPU 利用率")} value={known(machine?.gpu) ? String(Math.round(machine!.gpu)) : "—"} unit="%">
          <Sparkline values={history.gpu} height={sparkHeight} />
          {known(machine?.gpu) && <Meter percent={machine!.gpu} />}
        </Card>
        <Card title={t("显存占用")} value={known(machine?.gpuMemory) ? (machine!.gpuMemory / (1024 ** 3)).toFixed(2) : "—"} unit="GB" />
        <div className="card min-w-0 rounded-xl border border-border p-3">
          <div className="text-xs text-text-secondary">{t("图形处理器")}</div>
          <div className="mt-1">
            <Row label={t("GPU 核心数")} value={info?.gpuCores ? String(info.gpuCores) : "—"} />
            <Row label={t("显示器")} value={info?.displays?.length ? `${info.displays.length}` : "—"} />
            {info?.displays?.[0]?.hz ? <Row label={t("刷新率")} value={`${info.displays[0].hz} Hz`} /> : null}
          </div>
        </div>
      </div>
    ),
    memory: (
      <div className={`grid ${grid} ${gap}`}>
        <Card
          title={t("内存占用")}
          value={known(sample?.memory.used) ? (sample!.memory.used / (1024 ** 3)).toFixed(1) : "—"}
          unit="GB"
          detail={known(sample?.memory.total) ? `/ ${(sample!.memory.total / (1024 ** 3)).toFixed(0)} GB` : undefined}
        >
          <Meter percent={sample?.memory.total ? (sample.memory.used / sample.memory.total) * 100 : 0} />
        </Card>
        <div className="card min-w-0 rounded-xl border border-border p-3">
          <div className="text-xs text-text-secondary">{t("内存分布")}</div>
          <div className="mt-1">
            <Row label={t("App 内存")} value={formatBytes(sample?.memory.app ?? 0)} />
            <Row label={t("联动内存")} value={formatBytes(sample?.memory.wired ?? 0)} />
            <Row label={t("压缩内存")} value={formatBytes(sample?.memory.compressed ?? 0)} />
            <Row label={t("缓存文件")} value={formatBytes(sample?.memory.cached ?? 0)} />
            {sample && sample.memory.swapUsed > 0 && (
              <Row label={t("交换空间")} value={`${formatBytes(sample.memory.swapUsed)} / ${formatBytes(sample.memory.swapTotal)}`} />
            )}
          </div>
        </div>
      </div>
    ),
    disk: (
      <div className={`grid ${grid} ${gap}`}>
        <Card
          title={t("磁盘可用")}
          value={known(sample?.disk.free) ? (sample!.disk.free / (1024 ** 3)).toFixed(0) : "—"}
          unit="GB"
          detail={known(sample?.disk.total) ? `/ ${(sample!.disk.total / (1024 ** 3)).toFixed(0)} GB` : undefined}
        >
          <Meter percent={sample?.disk.total ? ((sample.disk.total - sample.disk.free) / sample.disk.total) * 100 : 0} />
        </Card>
        <div className="card min-w-0 rounded-xl border border-border p-3">
          <div className="text-xs text-text-secondary">{t("磁盘读写")}</div>
          <div className="mt-1">
            <Row label={t("读取")} value={fmtRate(machine?.diskRead)} />
            <Row label={t("写入")} value={fmtRate(machine?.diskWrite)} />
            <Row label={t("磁盘温度")} value={`${fmtTemp(machine?.diskTemp)} °C`} />
            {info?.ssd?.model && <Row label={t("型号")} value={info.ssd.model} />}
            {info?.ssd?.smart && <Row label={t("寿命消耗")} value={`${info.ssd.used}%`} />}
          </div>
        </div>
      </div>
    ),
    network: (
      <div className={`grid ${grid} ${gap}`}>
        <Card title={t("下载速率")} value={fmtRate(machine?.netDown).split(" ")[0]} unit={fmtRate(machine?.netDown).split(" ")[1]}>
          <Sparkline values={history.netDown} height={sparkHeight} />
        </Card>
        <Card title={t("上传速率")} value={fmtRate(machine?.netUp).split(" ")[0]} unit={fmtRate(machine?.netUp).split(" ")[1]}>
          <Sparkline values={history.netUp} height={sparkHeight} />
        </Card>
        <div className="card min-w-0 rounded-xl border border-border p-3">
          <div className="text-xs text-text-secondary">{t("连接")}</div>
          <div className="mt-1">
            <Row label={t("网络类型")} value={machine?.netKind === "wifi" ? t("Wi-Fi") : machine?.netKind === "ethernet" ? t("以太网") : "—"} />
            <Row label={t("更新时间")} value={sample ? new Date(sample.updatedAt).toLocaleTimeString() : "—"} />
          </div>
        </div>
      </div>
    ),
    power: (
      <div className={`grid ${grid} ${gap}`}>
        <Card
          title={t("电池电量")}
          value={battery ? String(battery.percent) : "—"}
          unit="%"
          detail={batteryState(battery, t)}
        >
          <Meter percent={battery?.percent ?? 0} />
        </Card>
        <div className="card min-w-0 rounded-xl border border-border p-3">
          <div className="text-xs text-text-secondary">{t("电池与电源")}</div>
          <div className="mt-1">
            <Row label={t("循环次数")} value={battery?.cycles ? String(battery.cycles) : "—"} />
            <Row label={t("最大容量")} value={battery?.maxCapacity ? `${battery.maxCapacity}%` : "—"} />
            <Row label={t("电池状况")} value={battery?.condition || "—"} />
            <Row label={t("电池温度")} value={`${fmtTemp(battery?.temperature)} °C`} />
            <Row label={t("电源适配器")} value={battery?.adapterWatts ? `${battery.adapterWatts} W` : "—"} />
            <Row label={t("整机功耗")} value={machine?.power ? `${machine.power.toFixed(1)} W` : "—"} />
            {known(machine?.fanCount) && (
              <Row label={t("风扇转速")} value={machine?.fans?.length ? machine.fans.join(" / ") : "—"} />
            )}
          </div>
        </div>
      </div>
    ),
  };

  return (
    <section className="min-w-0" aria-label={t("系统状态")}>
      <UnderlineTabs items={tabItems} value={tab} onChange={(key) => setTab(key as TabKey)} label={t("系统状态分类")} />
      <div
        className={compact ? "mt-2" : "mt-3"}
        role="tabpanel"
        aria-label={tab === "schedule" ? t("定时") : labels[tab]}
      >
        {tab === "schedule" ? scheduleContent : content[tab]}
        {tab === "overview" && overviewExtra}
      </div>
    </section>
  );
}
