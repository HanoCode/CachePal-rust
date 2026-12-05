import { useEffect, useRef, useState } from "react";
import type { LucideIcon } from "lucide-react";
import {
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Copy,
  Cpu,
  HardDrive,
  HeartPulse,
  History,
  Info,
  MemoryStick,
  RefreshCw,
  Sparkles,
  Thermometer,
  Wifi,
  X,
  XCircle,
} from "lucide-react";
import { Button } from "@/components/Button";
import { Drawer } from "@/components/Drawer";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { useSystemStatus } from "@/components/SystemStatusPanel";
import { useScanStore } from "@/stores/scanStore";
import { useT } from "@/lib/i18n";
import { formatBytes, formatScanTime } from "@/lib/format";
import { copyText as copyToClipboard } from "@/lib/clipboard";
import { fetchHistory, fetchOverview, fetchProcesses, type ProcessInfo } from "@/services/api";
import type { CleanRecord, OverviewDisk, OverviewSnapshot } from "@/services/types";
import type { AIAnalysisRequest } from "@/services/api";
import { Hint } from "@/components/Hint";

const RECORD_RANGES = [7, 30, 90] as const;
type RecordRange = (typeof RECORD_RANGES)[number];

function known(value: number | null | undefined): value is number {
  return typeof value === "number" && Number.isFinite(value) && value >= 0;
}

function formatRate(bytesPerSecond: number | null | undefined): string {
  if (!known(bytesPerSecond)) return "—";
  if (bytesPerSecond >= 1_000_000_000) return `${(bytesPerSecond / 1_000_000_000).toFixed(1)} GB/s`;
  if (bytesPerSecond >= 1_000_000) return `${(bytesPerSecond / 1_000_000).toFixed(1)} MB/s`;
  if (bytesPerSecond >= 1_000) return `${(bytesPerSecond / 1_000).toFixed(1)} KB/s`;
  return `${Math.round(bytesPerSecond)} B/s`;
}

/**
 * 概览：设备状态 / 硬件信息 / 空间清理 / 磁盘空间 / 清理记录。
 * 系统指标来自 sysstatus 真实采样，硬件与磁盘来自 Overview 接口。
 */
export function SystemOverview({
  onOpenScan,
  onOpenAnalysis,
  onOpenHistory,
}: {
  onOpenScan: () => void;
  onOpenAnalysis: () => void;
  onOpenAgents: () => void;
  onOpenHistory: () => void;
}) {
  const t = useT();
  const { sample, info } = useSystemStatus();
  const summary = useScanStore((s) => s.summary);
  const scanState = useScanStore((s) => s.state);
  const startScan = useScanStore((s) => s.startScan);
  const [overview, setOverview] = useState<OverviewSnapshot | null>(null);
  const [selectedMount, setSelectedMount] = useState<string | null>(null);
  const [diskMenuOpen, setDiskMenuOpen] = useState(false);
  const diskMenuRef = useRef<HTMLDivElement | null>(null);

  // 硬件信息与磁盘列表只需首帧加载一次；设备状态由 useSystemStatus 实时提供。
  useEffect(() => {
    let alive = true;
    void fetchOverview().then((next) => {
      if (alive) setOverview(next);
    }).catch(() => undefined);
    return () => { alive = false; };
  }, []);

  useEffect(() => {
    if (!diskMenuOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      if (!diskMenuRef.current?.contains(e.target as Node)) setDiskMenuOpen(false);
    };
    document.addEventListener("pointerdown", onPointerDown);
    return () => document.removeEventListener("pointerdown", onPointerDown);
  }, [diskMenuOpen]);

  const machine = sample?.machine ?? null;
  const memoryPercent = sample?.memory.total ? (sample.memory.used / sample.memory.total) * 100 : null;
  const disk = overview?.disk ?? null;
  const volumes = overview?.disks ?? [];
  // 后端未返回卷列表时（旧进程/接口不可用）仍给出当前盘一项，保证下拉可用。
  const menuDisks: OverviewDisk[] = volumes.length > 0
    ? volumes
    : disk
      ? [
          {
            name: disk.label,
            mountPoint: "@current",
            totalBytes: disk.totalBytes,
            availableBytes: disk.freeBytes,
            usedBytes: disk.totalBytes - disk.freeBytes,
            system: true,
          },
        ]
      : [];
  const activeMount = selectedMount ?? menuDisks.find((v) => v.system)?.mountPoint;
  const selectedVolume = menuDisks.find((v) => v.mountPoint === activeMount) ?? null;
  const diskLabel = selectedVolume?.name || disk?.label || t("系统盘");
  const diskFree = selectedVolume?.availableBytes ?? disk?.freeBytes ?? 0;
  const diskTotal = selectedVolume?.totalBytes ?? disk?.totalBytes ?? 0;
  const diskUsed = selectedVolume?.usedBytes ?? (disk ? disk.totalBytes - disk.freeBytes : 0);
  const osName = overview
    ? overview.hardware.osName === "darwin"
      ? "macOS"
      : overview.hardware.osName === "windows"
        ? "Windows"
        : overview.hardware.osName === "linux"
          ? "Linux"
          : overview.hardware.osName
    : "";

  return (
    <div className="overview-page flex min-w-0 flex-1 flex-col p-6">
      <h1 className="mb-4 text-balance text-lg font-semibold">{t("概览")}</h1>

      {/* 跨域组合分析：把磁盘用量与清理候选合并成一次只读体检。 */}
      {(() => {
        const cleanupItems: AIAnalysisRequest["items"] = (summary?.sources ?? [])
          .flatMap((s) => s.items)
          .map((it) => ({
            id: it.id,
            name: it.displayName,
            category: "cache",
            sizeBytes: it.bytes,
            itemCount: it.fileCount,
            risk: it.risk ?? "confirm",
            selectable: Boolean(it.selectable ?? true),
            note: it.deleteEffect,
          }));
        const diskItems: AIAnalysisRequest["items"] = menuDisks.map((d) => ({
          id: d.mountPoint,
          name: d.name,
          category: "disk",
          sizeBytes: d.usedBytes,
          itemCount: 0,
          risk: d.totalBytes > 0 && d.availableBytes / d.totalBytes < 0.15 ? "confirm" : "informational",
          selectable: false,
          note: t("可用 {free}", { free: formatBytes(d.availableBytes) }),
        }));
        if (cleanupItems.length === 0 && diskItems.length === 0) return null;
        return (
          <div className="mb-4">
            <AIAnalysisCard
              domain="cross"
              crossParts={[
                { domain: "cleanup", items: cleanupItems },
                { domain: "disk-analysis", items: diskItems },
              ]}
              userGoal={t("综合评估空间占用与可清理项")}
              compact
              onAdvice={() => onOpenAnalysis?.()}
            />
          </div>
        );
      })()}

      {/* 设备状态 + 硬件信息 */}
      <section className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <section className="card min-w-0 rounded-xl border border-border p-5">
          <div className="flex items-center justify-between gap-2">
            <div className="text-lg font-medium">{t("设备状态")}</div>
            <div className="tabular flex items-center gap-1.5 rounded-lg bg-surface-2 px-2.5 py-1 text-sm">
              <HeartPulse size={14} className="shrink-0 text-text-secondary" aria-hidden="true" />
              <span className="text-text-secondary">{t("健康")}</span>
              <span
                className={`font-semibold ${sample ? (sample.health >= 80 ? TONE_TEXT.ok : sample.health >= 60 ? TONE_TEXT.warn : TONE_TEXT.crit) : ""}`}
              >
                {sample ? sample.health : "—"}
              </span>
            </div>
          </div>
          <div className="mt-4 grid grid-cols-2 gap-x-4 gap-y-4 sm:grid-cols-4">
            <Metric
              icon={Cpu}
              label={t("CPU")}
              value={sample ? String(Math.round(sample.cpu.usage)) : "—"}
              unit="%"
              tone={metricTone("usage", sample ? sample.cpu.usage : null)}
            />
            <Metric
              icon={MemoryStick}
              label={t("内存")}
              value={memoryPercent !== null ? String(Math.round(memoryPercent)) : "—"}
              unit="%"
              tone={metricTone("usage", memoryPercent)}
            />
            <Metric
              icon={Cpu}
              label={t("GPU")}
              value={known(machine?.gpu) ? String(Math.round(machine!.gpu)) : "—"}
              unit="%"
              tone={metricTone("usage", machine?.gpu)}
            />
            <Metric
              icon={Thermometer}
              label={t("CPU 温度")}
              value={known(machine?.chipTemp) && machine!.chipTemp > 0 ? String(Math.round(machine!.chipTemp)) : "—"}
              unit="°C"
              tone={metricTone("temp", machine?.chipTemp && machine!.chipTemp > 0 ? machine!.chipTemp : null)}
            />
          </div>
          <div className="mt-4 grid grid-cols-1 gap-3 border-t border-border pt-4">
            <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
              <span className="flex shrink-0 items-center gap-2 text-text-secondary">
                <Wifi size={14} aria-hidden="true" />
                {machine?.netKind === "ethernet"
                  ? t("以太网")
                  : machine?.netKind === "wifi"
                    ? t("Wi-Fi")
                    : machine?.netKind === "tunnel"
                      ? t("VPN / 隧道")
                      : t("网络")}
              </span>
              <span className="tabular flex min-w-0 flex-wrap items-baseline gap-x-1.5 gap-y-1">
                <span className="text-text-secondary">{t("上传")}</span>
                <span className="font-medium">{formatRate(machine?.netUp)}</span>
                <span className="ml-3 text-text-secondary">{t("下载")}</span>
                <span className="font-medium">{formatRate(machine?.netDown)}</span>
              </span>
            </div>
            <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
              <span className="flex shrink-0 items-center gap-2 text-text-secondary">
                <HardDrive size={14} aria-hidden="true" />
                {t("所有磁盘")}
              </span>
              <span className="tabular flex min-w-0 flex-wrap items-baseline gap-x-1.5 gap-y-1">
                <span className="text-text-secondary">{t("读取")}</span>
                <span className="font-medium">{formatRate(machine?.diskRead)}</span>
                <span className="ml-3 text-text-secondary">{t("写入")}</span>
                <span className="font-medium">{formatRate(machine?.diskWrite)}</span>
              </span>
            </div>
          </div>
        </section>

        <HardwareCard overview={overview} model={info?.model} osName={osName} />
      </section>

      {/* 空间清理 + 磁盘空间 */}
      <section className="mt-4 grid grid-cols-1 gap-4 lg:grid-cols-2">
        <CleanupCard
          snapshot={overview}
          summary={summary}
          onOpenScan={onOpenScan}
          onRescan={() => void startScan()}
          scanning={scanState === "scanning"}
        />

        <section className="card min-w-0 rounded-xl border border-border p-5">
          <div className="relative inline-block" ref={diskMenuRef}>
            <button
              type="button"
              onClick={() => setDiskMenuOpen((v) => !v)}
              aria-haspopup="menu"
              aria-expanded={diskMenuOpen}
              className="focus-ring interactive inline-flex w-fit items-center gap-2 rounded-xl bg-accent-soft px-3 py-2 text-left text-sm font-medium hover:opacity-90"
            >
              <HardDrive size={15} aria-hidden="true" />
              <span className="max-w-40 truncate">{diskLabel}</span>
              <ChevronDown size={12} className="shrink-0 text-text-muted" aria-hidden="true" />
            </button>
            {diskMenuOpen && (
              <div
                className="absolute left-0 top-full z-30 mt-1 max-h-64 w-max min-w-full max-w-64 overflow-auto rounded-xl border border-border bg-surface p-1.5 shadow-lg"
                role="menu"
              >
                {menuDisks.length > 0 ? (
                  menuDisks.map((v) => {
                    const active = v.mountPoint === activeMount;
                    return (
                      <button
                        key={v.mountPoint}
                        type="button"
                        role="menuitemradio"
                        aria-checked={active}
                        onClick={() => {
                          setSelectedMount(v.mountPoint);
                          setDiskMenuOpen(false);
                        }}
                        className={`focus-ring interactive flex w-full items-center gap-2 rounded-lg px-3 py-2 text-left text-sm ${
                          active ? "text-accent" : "hover:bg-surface-2"
                        }`}
                      >
                        <span className="min-w-0 flex-1 truncate">{v.name}</span>
                        {active && <Check size={14} className="shrink-0 text-accent" aria-hidden="true" />}
                      </button>
                    );
                  })
                ) : (
                  <div className="px-3 py-2 text-sm text-text-muted">{t("未发现可用磁盘")}</div>
                )}
              </div>
            )}
          </div>
          <div className="mt-3 flex items-baseline gap-2">
            <span className="tabular text-3xl font-semibold tracking-tight">
              {selectedVolume || disk ? formatBytes(diskFree) : "—"}
            </span>
            <span className="text-sm text-text-secondary">{t("可用")}</span>
          </div>
          <div className="mt-3 h-2 overflow-hidden rounded-full bg-surface-2">
            <div
              className="h-full rounded-full bg-[var(--regenerable)] transition-[width] duration-500"
              style={{ width: diskTotal > 0 ? `${(diskUsed / diskTotal) * 100}%` : "0%" }}
            />
          </div>
          <div className="tabular mt-2 flex items-center justify-between text-xs text-text-muted">
            <span>
              {t("总容量")} {diskTotal > 0 ? formatBytes(diskTotal) : "—"}
            </span>
            <span>
              {t("已用")} {diskTotal > 0 ? formatBytes(diskUsed) : "—"}
            </span>
          </div>
          <div className="mt-3 flex justify-end">
            <button
              type="button"
              onClick={onOpenAnalysis}
              className="focus-ring interactive flex items-center gap-1 text-sm text-text-secondary hover:text-text"
            >
              {t("分析空间占用")}
              <ChevronRight size={14} aria-hidden="true" />
            </button>
          </div>
        </section>
      </section>

      {/* 最忙进程：复用进程服务，仅展示前五名；sysmaintProcess 关闭时显示引导 */}
      <BusiestProcesses />

      {/* 清理记录 */}
      <RecordsCard onOpenScan={onOpenScan} onOpenHistory={onOpenHistory} />
    </div>
  );
}

type MetricTone = "default" | "ok" | "warn" | "crit";

const TONE_TEXT: Record<MetricTone, string> = {
  default: "text-text",
  ok: "text-[var(--regenerable)]",
  warn: "text-[var(--redownload)]",
  crit: "text-[var(--destructive)]",
};

const TONE_BAR: Record<MetricTone, string> = {
  default: "bg-accent",
  ok: "bg-[var(--regenerable)]",
  warn: "bg-[var(--redownload)]",
  crit: "bg-[var(--destructive)]",
};

/**
 * 指标状态色沿用 CachePal 默认规则：
 * 利用率 <70 绿 / 70-90 橙 / ≥90 红；温度 <60 绿 / 60-80 橙 / ≥80 红。
 */
function metricTone(kind: "usage" | "temp", value: number | null | undefined): MetricTone {
  if (!known(value)) return "default";
  const [warn, crit] = kind === "temp" ? [60, 80] : [70, 90];
  if (value < warn) return "ok";
  if (value < crit) return "warn";
  return "crit";
}

function Metric({
  icon: Icon,
  label,
  value,
  unit,
  tone = "default",
}: {
  icon: LucideIcon;
  label: string;
  value: string;
  unit?: string;
  tone?: MetricTone;
}) {
  return (
    <div className="min-w-0">
      <div className="flex items-center gap-2 text-xs text-text-secondary">
        <Icon size={14} className="shrink-0" aria-hidden="true" />
        <span className="truncate">{label}</span>
      </div>
      <div className={`tabular mt-2 text-2xl font-semibold leading-none ${TONE_TEXT[tone]}`}>
        {value}
        {unit && value !== "—" && <span className="ml-1 text-sm font-medium text-text-secondary">{unit}</span>}
      </div>
      <div className={`mt-2 h-1 w-8 rounded-full ${TONE_BAR[tone]}`} />
    </div>
  );
}

function HwRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-3 py-2 text-sm">
      <span className="w-10 shrink-0 text-text-secondary">{label}</span>
      <span className="tabular min-w-0 truncate text-right font-medium">{value}</span>
    </div>
  );
}

function HardwareCard({
  overview,
  model,
  osName,
}: {
  overview: OverviewSnapshot | null;
  model?: string;
  osName: string;
}) {
  const t = useT();
  const [copied, setCopied] = useState(false);
  const hw = overview?.hardware;
  const cpuText = hw
    ? [hw.cpuName, hw.coreCount > 0 ? `${hw.coreCount} 核` : "", hw.threadCount > 0 ? `${hw.threadCount} 线程` : ""]
        .filter(Boolean)
        .join(" · ")
    : "";
  const gpuText = hw?.gpuName || "—";
  const sysText = [osName, hw?.osVersion, hw?.arch].filter(Boolean).join(" · ") || "—";
  const copyText = [
    `${t("设备")}：${model || hw?.deviceName || "—"}`,
    `${t("CPU")}：${cpuText || "—"}`,
    `${t("内存")}：${hw?.memoryBytes ? formatBytes(hw.memoryBytes) : "—"}`,
    `${t("GPU")}：${gpuText}`,
    `${t("系统")}：${sysText}`,
  ].join("\n");

  const copy = async () => {
    const ok = await copyToClipboard(copyText);
    if (ok) {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    }
    // 剪贴板不可用时静默失败，不阻断页面。
  };

  return (
    <section className="card min-w-0 rounded-xl border border-border p-5">
      <div className="flex items-center justify-between">
        <div className="text-lg font-medium">{t("硬件信息")}</div>
        <button
          type="button"
          onClick={() => void copy()}
          className="focus-ring interactive flex h-[var(--control-h-sm)] w-[var(--control-h-sm)] items-center justify-center rounded-md text-text-muted hover:text-text"
          aria-label={t("复制硬件信息")}
        >
          {copied ? <Check size={14} className="text-accent" aria-hidden="true" /> : <Copy size={14} aria-hidden="true" />}
        </button>
      </div>
      <div className="mt-3">
        <HwRow label={t("设备")} value={model || hw?.deviceName || "—"} />
        <HwRow label={t("CPU")} value={cpuText || "—"} />
        <HwRow label={t("内存")} value={hw?.memoryBytes ? formatBytes(hw.memoryBytes) : "—"} />
        <HwRow label={t("GPU")} value={gpuText} />
        <HwRow label={t("系统")} value={sysText} />
      </div>
    </section>
  );
}

function CleanupCard({
  snapshot,
  summary,
  onOpenScan,
  onRescan,
  scanning,
}: {
  snapshot: OverviewSnapshot | null;
  summary: ReturnType<typeof useScanStore.getState>["summary"];
  onOpenScan: () => void;
  onRescan: () => void;
  scanning: boolean;
}) {
  const t = useT();
  const bytes = snapshot?.cleanup.reclaimableBytes ?? summary?.reclaimableBytes ?? 0;
  return (
    <section className="card min-w-0 rounded-xl border border-border p-5">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2 text-lg font-medium">
          <Sparkles size={16} aria-hidden="true" />
          {t("空间清理")}
        </div>
        <Info size={14} className="text-text-muted" aria-hidden="true" />
      </div>
      <p className="mt-4 text-sm text-text-secondary">{t("快速检查结果")}</p>
      <div className="mt-2 flex items-baseline gap-2">
        <span className="tabular text-3xl font-semibold tracking-tight text-accent">{formatBytes(bytes)}</span>
      </div>
      <p className="mt-2 text-sm text-text-muted">
        {summary ? `${summary.disk.label} · ${t("检查时间")}：${formatScanTime(summary.scannedAt)}` : t("尚未进行扫描")}
      </p>
      <div className="mt-4 flex flex-wrap items-center gap-2">
        <Button variant="primary" onClick={onOpenScan}>
          {t("查看并清理")}
        </Button>
        <Button variant="ghost" icon={RefreshCw} onClick={onRescan} disabled={scanning}>
          {t("重新检查")}
        </Button>
      </div>
    </section>
  );
}

function RecordsCard({
  onOpenScan,
  onOpenHistory,
}: {
  onOpenScan: () => void;
  onOpenHistory: () => void;
}) {
  const t = useT();
  const [tab, setTab] = useState<"records" | "space">("records");
  const [range, setRange] = useState<RecordRange>(30);
  const [records, setRecords] = useState<CleanRecord[] | null>(null);

  useEffect(() => {
    let alive = true;
    void fetchHistory()
      .then((list) => {
        if (alive) setRecords(list);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);

  const cutoff = Date.now() - range * 86_400_000;
  const filtered = (records ?? []).filter((r) => Date.parse(r.startedAt) >= cutoff);
  const shown = filtered.slice(0, 6);

  return (
    <section className="card mt-4 min-w-0 rounded-xl border border-border p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-4" role="tablist" aria-label={t("概览记录")}>
          {(
            [
              ["records", t("清理记录")],
              ["space", t("磁盘空间")],
            ] as const
          ).map(([key, label]) => (
            <button
              key={key}
              type="button"
              role="tab"
              aria-selected={tab === key}
              onClick={() => setTab(key)}
              className={`focus-ring border-b-2 pb-1 text-md font-medium transition-colors ${
                tab === key ? "border-accent text-accent" : "border-transparent text-text-secondary hover:text-text"
              }`}
            >
              {label}
            </button>
          ))}
        </div>
        <div className="flex items-center gap-2">
          <div className="flex items-center gap-1 rounded-lg bg-surface-2 p-1">
            {RECORD_RANGES.map((days) => (
              <button
                key={days}
                type="button"
                onClick={() => setRange(days)}
                className={`focus-ring h-[var(--control-h-sm)] rounded-md px-2 text-xs transition-colors ${
                  range === days ? "bg-[var(--accent-soft)] font-medium text-accent" : "text-text-secondary hover:text-text"
                }`}
              >
                {t("{n} 天", { n: days })}
              </button>
            ))}
          </div>
          <button
            type="button"
            onClick={onOpenHistory}
            className="focus-ring interactive flex items-center gap-1 text-sm text-text-secondary hover:text-text"
          >
            {t("操作历史")}
            <ChevronRight size={14} aria-hidden="true" />
          </button>
        </div>
      </div>

      {tab === "records" ? (
        shown.length > 0 ? (
          <ul className="mt-3">
            {shown.map((r) => (
              <li
                key={r.id}
                className="flex items-center justify-between gap-3 rounded-lg px-2 py-2 text-sm hover:bg-[var(--dialog-warm)]"
              >
                <div className="min-w-0">
                  <div className="font-medium">{formatScanTime(r.startedAt)}</div>
                  <div className="truncate text-text-muted">
                    {r.sources.length > 0 ? r.sources.join("、") : r.method === "trash" ? t("移入回收站") : t("永久删除")}
                  </div>
                </div>
                <span className="tabular shrink-0 font-medium text-accent">+{formatBytes(r.reclaimedBytes)}</span>
              </li>
            ))}
          </ul>
        ) : (
          <div className="flex flex-col items-center gap-2 py-8 text-center">
            <History size={20} className="text-text-muted" aria-hidden="true" />
            <div className="text-lg font-medium">{t("暂无释放空间记录")}</div>
            <p className="text-sm text-text-secondary">{t("完成一次清理后，即可查看每天释放的空间变化")}</p>
            <button
              type="button"
              onClick={onOpenScan}
              className="focus-ring interactive mt-2 flex items-center gap-1 text-sm text-accent hover:underline"
            >
              {t("开始扫描")}
              <ChevronRight size={14} aria-hidden="true" />
            </button>
          </div>
        )
      ) : (
        <SpaceTab />
      )}
    </section>
  );
}

/** 从启动命令推断来源，给抽屉里的白话说明用；不修改进程本身。 */
function processOrigin(command: string, t: ReturnType<typeof useT>): string {
  const cmd = command.trim();
  if (!cmd) return t("无法读取启动命令，来源未知");
  const exe = cmd.split(/\s+/)[0]?.replace(/^["']|["']$/g, "") ?? "";
  if (/\.app\/Contents\/MacOS\//.test(exe)) {
    const app = exe.match(/\/([^/]+\.app)\/Contents\/MacOS\//)?.[1]?.replace(/\.app$/, "");
    return t("来自已安装应用「{app}」", { app: app || t("未知应用") });
  }
  if (/^\/(System|usr|bin|sbin)\//.test(exe)) return t("macOS 系统自带组件");
  if (/^\/(Users|home)\//.test(exe)) return t("位于用户目录的程序");
  return t("从 {path} 启动", { path: exe });
}

interface ProcessFlag {
  ok: boolean;
  reason: string;
}

/** 缓存清理看 guard（agent 运行时否决依赖它的缓存）；结束权限对齐服务端 KillUser。 */
function processFlags(
  p: ProcessInfo,
  current: string,
  t: ReturnType<typeof useT>,
): { cache: ProcessFlag; terminate: ProcessFlag } {
  const cache: ProcessFlag = p.agentId
    ? {
        ok: false,
        reason: t("{agent} 正在运行，依赖它的缓存被安全守卫拦截；结束该进程后才可清理。", {
          agent: p.agent || p.name,
        }),
      }
    : { ok: true, reason: t("未发现该进程触发缓存清理守卫。") };

  let terminate: ProcessFlag;
  if (!current) {
    terminate = { ok: false, reason: t("无法确认当前用户，服务端不会结束进程。") };
  } else if (!p.user) {
    terminate = { ok: false, reason: t("无法确认进程属主，服务端不会结束进程。") };
  } else if (p.user !== current) {
    terminate = {
      ok: false,
      reason: t("该进程属于 {user}，只能结束当前用户自己的进程。", { user: p.user }),
    };
  } else if (p.agentId) {
    terminate = { ok: true, reason: t("属于当前用户；AI agent 进程需二次确认，避免中断会话。") };
  } else {
    terminate = { ok: true, reason: t("属于当前用户，可直接结束。") };
  }

  return { cache, terminate };
}

function FlagBadge({ label, flag }: { label: string; flag: ProcessFlag }) {
  return (
    <Hint content={flag.reason}><span
      className={`inline-flex h-[var(--control-h-sm)] shrink-0 items-center gap-1 rounded-full px-2 text-2xs font-medium ${
        flag.ok ? "bg-regenerable-soft text-regenerable" : "bg-destructive-soft text-destructive"
      }`}
    >
      {flag.ok ? <Check size={10} /> : <X size={10} />}
      {label}
    </span></Hint>
  );
}

/** 最忙进程卡：按 CPU 降序取前五，只读；点击行弹出详情抽屉。 */
function BusiestProcesses() {
  const t = useT();
  const [items, setItems] = useState<ProcessInfo[]>([]);
  const [current, setCurrent] = useState("");
  const [denied, setDenied] = useState(false);
  const [detail, setDetail] = useState<ProcessInfo | null>(null);

  // 最忙进程只需首帧加载一次；需要实时更新的用户可前往专门的进程页。
  useEffect(() => {
    let alive = true;
    void fetchProcesses(1, 5, "").then((next) => {
      if (!alive) return;
      setDenied(next.denied);
      setCurrent(next.current);
      setItems(next.items.slice(0, 5));
    }).catch(() => {
      if (alive) setItems([]);
    });
    return () => { alive = false; };
  }, []);

  const detailFlags = detail ? processFlags(detail, current, t) : null;

  return (
    <>
      <section className="card mt-4 min-w-0 rounded-xl border border-border p-5">
        <div className="text-lg font-medium">{t("最忙进程")}</div>
        {denied ? (
          <p className="mt-3 text-sm text-text-secondary">
            {t("进程模块未开启。可在设置 → 系统维护中开启后在「进程」页查看完整列表。")}
          </p>
        ) : items.length > 0 ? (
          <ul className="mt-3 divide-y divide-border">
            {items.map((p) => {
              const flags = processFlags(p, current, t);
              return (
                <li key={p.pid}>
                  <button
                    type="button"
                    onClick={() => setDetail(p)}
                    className="focus-ring interactive flex w-full items-center justify-between gap-3 rounded-lg py-2 text-left text-sm hover:bg-surface-2/60"
                  >
                    <span className="flex min-w-0 items-center gap-2">
                      {p.iconDataUrl ? (
                        <img src={p.iconDataUrl} alt="" className="size-6 shrink-0 rounded-md" />
                      ) : (
                        <span className="grid size-6 shrink-0 place-items-center rounded-md bg-surface-2 text-2xs">{p.name.slice(0, 1).toUpperCase()}</span>
                      )}
                      <span className="min-w-0 truncate font-medium">{p.name}</span>
                      <FlagBadge label={t("缓存")} flag={flags.cache} />
                      <FlagBadge label={t("结束")} flag={flags.terminate} />
                    </span>
                    <span className="tabular shrink-0 text-text-secondary">{p.cpu.toFixed(1)}%</span>
                  </button>
                </li>
              );
            })}
          </ul>
        ) : (
          <p className="mt-3 text-sm text-text-muted">{t("暂无进程数据")}</p>
        )}
      </section>

      <Drawer open={detail !== null} onClose={() => setDetail(null)} title={t("进程详情")}>
        {detail && (
          <div className="space-y-5">
            <div className="flex items-center gap-3">
              {detail.iconDataUrl ? (
                <img src={detail.iconDataUrl} alt="" className="size-12 rounded-xl" />
              ) : (
                <span className="grid size-12 place-items-center rounded-xl bg-surface-2 text-lg">{detail.name.slice(0, 1).toUpperCase()}</span>
              )}
              <div className="min-w-0">
                <div className="truncate font-semibold">{detail.appName || detail.name}</div>
                <div className="text-xs text-text-muted">PID {detail.pid}{detail.agent ? ` · ${detail.agent}` : ""}</div>
              </div>
            </div>

            <div className="rounded-lg bg-surface-2 px-3 py-3 text-sm leading-relaxed text-text-secondary">
              {t("{app} 正在运行。{origin}。由 {user} 启动，当前占用 CPU {cpu}%、内存 {mem}。", {
                app: detail.appName || detail.name,
                origin: processOrigin(detail.command, t),
                user: detail.user || t("未知用户"),
                cpu: detail.cpu.toFixed(1),
                mem: formatBytes(detail.rssBytes),
              })}
            </div>

            {detailFlags && (
              <div className="space-y-2">
                <div className="text-xs text-text-muted">{t("清理与操作")}</div>
                {([
                  [t("缓存清理"), detailFlags.cache],
                  [t("进程结束"), detailFlags.terminate],
                ] as const).map(([label, flag]) => (
                  <div key={label} className="flex items-start gap-2 rounded-lg border border-border px-3 py-2.5">
                    <span className={`mt-0.5 shrink-0 ${flag.ok ? "text-regenerable" : "text-destructive"}`}>
                      {flag.ok ? <CheckCircle2 size={15} /> : <XCircle size={15} />}
                    </span>
                    <div className="min-w-0">
                      <div className="text-sm font-medium">
                        {label} · {flag.ok ? t("可") : t("不可")}
                      </div>
                      <div className="mt-0.5 text-xs leading-relaxed text-text-muted">{flag.reason}</div>
                    </div>
                  </div>
                ))}
              </div>
            )}

            <dl className="grid grid-cols-[88px_1fr] gap-y-2.5 text-sm">
              <dt className="text-text-muted">{t("进程名")}</dt>
              <dd className="min-w-0 truncate">{detail.name}</dd>
              <dt className="text-text-muted">{t("父进程")}</dt>
              <dd className="font-mono">{detail.ppid > 0 ? detail.ppid : "—"}</dd>
              <dt className="text-text-muted">{t("监听端口")}</dt>
              <dd className="font-mono text-xs">{detail.ports?.length ? detail.ports.map((port) => `:${port}`).join("、") : "—"}</dd>
              <dt className="text-text-muted">{t("启动时间")}</dt>
              <dd>{detail.startTime || "—"}</dd>
              <dt className="text-text-muted">{t("运行用户")}</dt>
              <dd>{detail.user || "—"}</dd>
            </dl>

            <div>
              <div className="text-xs text-text-muted">{t("启动命令")}</div>
              <pre className="mt-1.5 max-h-40 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-surface-2 p-3 font-mono text-xs">{detail.command || "—"}</pre>
            </div>
          </div>
        )}
      </Drawer>
    </>
  );
}

/** 磁盘空间 Tab：当前启动盘占用与 SSD 健康度，均为真实读数。 */
function SpaceTab() {
  const t = useT();
  const { sample, info } = useSystemStatus();
  const disk = sample?.disk;
  const used = disk ? disk.total - disk.free : 0;
  return (
    <div className="mt-3">
      <div className="tabular flex items-center justify-between text-sm text-text-secondary">
        <span>
          {t("总容量")} {disk ? formatBytes(disk.total) : "—"}
        </span>
        <span>
          {t("已用")} {disk ? formatBytes(used) : "—"}
        </span>
        <span>
          {t("可用")} {disk ? formatBytes(disk.free) : "—"}
        </span>
      </div>
      <div className="mt-3 h-2 overflow-hidden rounded-full bg-surface-2">
        <div
          className="h-full rounded-full bg-[var(--regenerable)] transition-[width] duration-500"
          style={{ width: disk && disk.total > 0 ? `${(used / disk.total) * 100}%` : "0%" }}
        />
      </div>
      <div className="mt-4 flex items-center justify-between text-sm">
        <span className="text-text-secondary">{t("SSD 健康")}</span>
        <span className="tabular font-medium">{info?.ssd?.smart ? `${Math.max(0, 100 - info.ssd.used)}%` : "—"}</span>
      </div>
    </div>
  );
}
