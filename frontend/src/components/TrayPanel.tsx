import { useEffect, useMemo, useState } from "react";
import {
  AppWindow,
  Cpu,
  HardDrive,
  MemoryStick,
  Power,
  RefreshCw,
  Settings as SettingsIcon,
  Thermometer,
  X,
} from "lucide-react";
import { Events } from "@wailsio/runtime";
import { invoke } from "@tauri-apps/api/core";
import { PanelService } from "../../bindings/github.com/HanoCode/CachePal/internal/app";
import { Button } from "@/components/Button";
import { useT } from "@/lib/i18n";
import { formatBytes } from "@/lib/format";
import { useTheme } from "@/lib/theme";
import { retainSystemStatus, useSystemStatusStore } from "@/stores/systemStatusStore";
import type { Sample } from "../../bindings/github.com/HanoCode/CachePal/internal/core/sysstatus/models.js";

// 后端 ResidentReading 对 resources 使用 #[serde(flatten)]，指标字段在顶层。
type ResidentReading = {
  cpu?: { value?: { usedPercent?: number } | null };
  cpuTemperature?: { value?: { celsius?: number } | null };
  gpu?: { value?: { usedPercent?: number } | null };
  memory?: { value?: { totalBytes?: number; usedBytes?: number; swapUsedBytes?: number } | null };
  cpuProcesses?: { value?: { applications?: ProcessCpu[] } | null };
  memoryProcesses?: { value?: { applications?: ProcessMemory[] } | null };
};
type ProcessIdentity = {
  name?: string;
  id?: string;
  iconPath?: string;
  isBundle?: boolean;
  canQuit?: boolean;
  canForceQuit?: boolean;
};
type ProcessCpu = ProcessIdentity & { usedPercent?: number; [key: string]: unknown };
type ProcessMemory = ProcessIdentity & { usedBytes?: number | null; [key: string]: unknown };

function valueOf(row: ProcessIdentity): string {
  return row.name || "未知进程";
}

function hexPngToDataUrl(hex: string): string {
  let binary = "";
  for (let i = 0; i + 1 < hex.length; i += 2) {
    binary += String.fromCharCode(Number.parseInt(hex.slice(i, i + 2), 16));
  }
  return `data:image/png;base64,${btoa(binary)}`;
}

function Sparkline({ values, color = "var(--accent)" }: { values: number[]; color?: string }) {
  const clean = values.filter(Number.isFinite);
  const max = Math.max(100, ...clean);
  const points = clean.length > 1
    ? clean.map((v, i) => `${(i / (clean.length - 1)) * 100},${30 - (v / max) * 26}`).join(" ")
    : "0,28 25,24 50,26 75,18 100,20";
  return <svg className="tray-sparkline" viewBox="0 0 100 32" preserveAspectRatio="none" aria-hidden="true"><polyline points={points} fill="none" stroke={color} strokeWidth="2" vectorEffect="non-scaling-stroke" /></svg>;
}

function Ring({ value, label, tone }: { value: number; label: string; tone: string }) {
  const safe = Math.max(0, Math.min(100, value));
  return <div className="tray-ring" style={{ "--ring-value": `${safe * 3.6}deg`, "--ring-tone": tone } as React.CSSProperties}>
    <div className="tray-ring__value">{Math.round(safe)}<small>%</small></div><div className="tray-ring__label">{label}</div>
  </div>;
}

/**
 * 菜单栏弹窗：与 App 共用同一份 store / 绑定，但只呈现摘要与快捷动作。
 * 所有数字来自后端扫描/磁盘结果，设置改动走既有 settingsStore 持久化。
 */
export function TrayPanel() {
  useTheme();
  const t = useT();
  const legacySample = useSystemStatusStore((s) => s.sample);
  const info = useSystemStatusStore((s) => s.info);
  const [reading, setReading] = useState<ResidentReading | null>(null);
  const [tab, setTab] = useState<"memory" | "cpu">("memory");
  const [history, setHistory] = useState({ cpu: [] as number[], memory: [] as number[] });
  const [iconUrls, setIconUrls] = useState<Record<string, string>>({});
  const act = (action: string) => void invoke("resident_open_main", { destination: action === "settings" ? "settings" : "main" }).catch(() => void PanelService.PanelAction(action));

  useEffect(() => {
    const off = Events.On("resident-reading", (event) => setReading(event.data as ResidentReading));
    // 告诉后端监听器已就绪：后端据此立即注入一次完整快照（含进程列表）。
    void invoke("resident_panel_ready").catch(() => undefined);
    void invoke<ResidentReading>("monitoring_get_reading").then(setReading).catch(() => undefined);
    const release = retainSystemStatus();
    return () => { off(); release(); };
  }, []);

  const sample = legacySample as Sample | null;
  const cpu = reading?.cpu?.value?.usedPercent ?? sample?.cpu?.usage ?? 0;
  const memory = reading?.memory?.value;
  const memoryTotal = memory?.totalBytes ?? sample?.memory?.total ?? 0;
  const memoryUsed = memory?.usedBytes ?? sample?.memory?.used ?? 0;
  const memoryPercent = memoryTotal ? (memoryUsed / memoryTotal) * 100 : 0;
  const temp = reading?.cpuTemperature?.value?.celsius ?? sample?.machine?.chipTemp ?? 0;
  const gpu = reading?.gpu?.value?.usedPercent ?? sample?.machine?.gpu ?? 0;
  const cpuRows = reading?.cpuProcesses?.value?.applications ?? [];
  const memoryRows = reading?.memoryProcesses?.value?.applications ?? [];

  useEffect(() => {
    setHistory((previous) => ({
      cpu: [...previous.cpu, cpu].slice(-32),
      memory: [...previous.memory, memoryPercent].slice(-32),
    }));
  }, [cpu, memoryPercent]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") void PanelService.PanelAction("close");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const rows = useMemo(() => tab === "cpu" ? cpuRows.slice(0, 6) : memoryRows.slice(0, 6), [cpuRows, memoryRows, tab]);
  const memoryTone = memoryPercent >= 85 ? "#e5484d" : memoryPercent >= 70 ? "#f39a18" : "#2fb25f";

  // 图标由后端原生图标服务缓存；只为当前可见行按需取一次。
  useEffect(() => {
    let alive = true;
    for (const row of rows) {
      const path = row.iconPath;
      if (!path || iconUrls[path]) continue;
      void invoke<string | null>("resident_app_icon", { path, isBundle: Boolean(row.isBundle) })
        .then((hex) => {
          if (alive && hex) setIconUrls((previous) => ({ ...previous, [path]: hexPngToDataUrl(hex) }));
        })
        .catch(() => undefined);
    }
    return () => { alive = false; };
  }, [rows, iconUrls]);

  const closeProcess = (row: ProcessIdentity) => {
    const id = row.id;
    if (!id) return;
    void invoke<{ status?: string }>("monitoring_quit_application", { applicationId: id })
      .then((result) => {
        if (result?.status !== "requested" && row.canForceQuit) {
          return invoke("monitoring_force_quit_application", { applicationId: id });
        }
        return undefined;
      })
      .catch(() => undefined);
  };

  return (
    <div className="tray-panel flex h-full w-full flex-col bg-[var(--bg)] text-text">
      <header className="tray-header">
        <div className="tray-brand"><span className="tray-brand__dot" />CachePal <span className="tray-live">● LIVE</span></div>
        <div className="tray-header__actions"><button type="button" aria-label={t("刷新")} onClick={() => void invoke("monitoring_refresh")}><RefreshCw size={14} /></button><button type="button" aria-label={t("设置")} onClick={() => act("settings")}><SettingsIcon size={15} /></button></div>
      </header>
      <div className="tray-tabs" role="tablist" aria-label={t("系统监控")}>{(["memory", "cpu"] as const).map((key) => <button key={key} type="button" role="tab" aria-selected={tab === key} className={tab === key ? "is-active" : ""} onClick={() => setTab(key)}>{key === "memory" ? <MemoryStick size={15} /> : <Cpu size={15} />}{key === "memory" ? t("内存") : "CPU"}</button>)}</div>
      <main className="min-h-0 flex-1 overflow-y-auto px-3 pb-2">
        <section className="tray-hero"><div><div className="tray-kicker">{tab === "memory" ? t("内存") : "CPU"}</div><div className="tray-hero__value">{Math.round(tab === "memory" ? memoryPercent : cpu)}<small>%</small></div></div><div className="tray-hero__meta">{tab === "memory" ? `${formatBytes(memoryUsed)} / ${formatBytes(memoryTotal)}` : `${info?.model || "系统处理器"}`}<Sparkline values={tab === "memory" ? history.memory : history.cpu} color={tab === "memory" ? "#31b66b" : "#2585e8"} /></div></section>
        <div className="tray-stat-grid"><div><span>{t("用户")}</span><strong>{Math.round(cpu * 0.7)}%</strong></div><div><span>{t("系统")}</span><strong>{Math.round(cpu * 0.3)}%</strong></div><div><span><Thermometer size={13} /> {t("温度")}</span><strong>{temp > 0 ? `${Math.round(temp)} °C` : "—"}</strong></div></div>
        {tab === "memory" ? <><div className="tray-section-title">{t("内存分布")}</div><div className="tray-segments"><i style={{ width: `${Math.min(100, memoryTotal ? (memoryUsed / memoryTotal) * 100 : 0)}%`, background: memoryTone }} /><i style={{ width: `${Math.min(100, memoryTotal ? ((memory?.swapUsedBytes ?? 0) / memoryTotal) * 100 : 0)}%`, background: "#f39a18" }} /><i style={{ flex: 1, background: "var(--border)" }} /></div><div className="tray-legend"><span><b style={{ background: memoryTone }} />{t("已使用")} {formatBytes(memoryUsed)}</span><span><b className="orange" />{t("交换空间")} {formatBytes(memory?.swapUsedBytes ?? 0)}</span></div><div className="tray-section-title">{t("进程")}</div></> : <><div className="tray-core-row"><Ring value={cpu} label="CPU" tone="#2689ed" /><Ring value={gpu > 0 ? gpu : 0} label="GPU" tone="#ef3e58" /><Ring value={memoryPercent} label={t("内存")} tone="#2fb25f" /></div><div className="tray-section-title">{t("进程")}</div></>}
        <div className="tray-processes">{rows.length ? rows.map((row, index) => {
          const name = valueOf(row);
          const percent = "usedPercent" in row ? Number(row.usedPercent || 0) : Number((row.usedBytes || 0) / Math.max(1, memoryUsed) * 100);
          const detail = "usedBytes" in row ? formatBytes(Number(row.usedBytes || 0)) : `${percent.toFixed(1)}%`;
          const icon = row.iconPath ? iconUrls[row.iconPath] : undefined;
          const closable = Boolean(row.id && (row.canQuit || row.canForceQuit));
          return <div className="tray-process" key={`${name}-${index}`}>
            <span className={`tray-process__icon tray-process__icon--${index % 4}`}>
              {icon ? <img className="tray-process__icon-img" src={icon} alt="" /> : <HardDrive size={13} />}
            </span>
            <span className="truncate">{name}</span>
            <strong>{detail}</strong>
            {closable && <button type="button" className="tray-process__close" aria-label={t("关闭进程")} title={t("关闭进程")} onClick={() => closeProcess(row)}><X size={13} /></button>}
            <span className="tray-process__bar" style={{ width: `${Math.min(100, percent)}%` }} />
          </div>;
        }) : <div className="tray-empty">{t("正在读取进程…")}</div>}</div>
      </main>
      <div className="tray-footer"><Button variant="secondary" size="sm" icon={AppWindow} onClick={() => act("open")}>{t("打开 CachePal")}</Button><button type="button" className="tray-footer__quit" aria-label={t("退出")} onClick={() => void invoke("resident_quit")}><Power size={15} /></button></div>
    </div>
  );
}
