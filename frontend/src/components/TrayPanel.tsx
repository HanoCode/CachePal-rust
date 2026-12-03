import { useEffect } from "react";
import {
  AppWindow,
  Download,
  ExternalLink,
  History,
  Power,
  RefreshCw,
  Settings as SettingsIcon,
  Sparkles,
} from "lucide-react";
import { PanelService } from "../../bindings/github.com/HanoCode/CachePal/internal/app";
import { BrandMark } from "@/components/BrandMark";
import { Button } from "@/components/Button";
import { Switch } from "@/components/controls";
import { DiskSegmentsBar } from "@/components/DiskMeterCard";
import { SystemStatusPanel, useSystemStatus } from "@/components/SystemStatusPanel";
import { useT } from "@/lib/i18n";
import { OFFICIAL_SITE_URL, openExternal } from "@/lib/links";
import { diskBreakdown, formatBytes } from "@/lib/format";
import { useTheme } from "@/lib/theme";
import type { DiskInfo, Settings } from "@/services/types";
import { useScanStore } from "@/stores/scanStore";
import { useSettingsStore } from "@/stores/settingsStore";
import { useUpdateStore } from "@/stores/updateStore";

const EMPTY_DISK: DiskInfo = {
  label: "",
  totalBytes: 1,
  freeBytes: 1,
  reclaimableBytes: 0,
};

/**
 * 菜单栏弹窗：与 App 共用同一份 store / 绑定，但只呈现摘要与快捷动作。
 * 所有数字来自后端扫描/磁盘结果，设置改动走既有 settingsStore 持久化。
 */
export function TrayPanel() {
  useTheme();
  const t = useT();
  const summary = useScanStore((s) => s.summary);
  const state = useScanStore((s) => s.state);
  const progress = useScanStore((s) => s.progress);
  const headerDisk = useScanStore((s) => s.headerDisk);
  const startScan = useScanStore((s) => s.startScan);
  const loadDisk = useScanStore((s) => s.loadDisk);
  const loadLastScan = useScanStore((s) => s.loadLastScan);
  const act = (action: string) => void PanelService.PanelAction(action);
  const settings = useSettingsStore((s) => s.settings);
  const updateSetting = <K extends keyof Settings>(key: K, value: Settings[K]) => {
    useSettingsStore.getState().update(key, value);
    act("settingsChanged");
  };
  const updateStatus = useUpdateStore((s) => s.status);
  const initUpdate = useUpdateStore((s) => s.init);
  const { sample, info } = useSystemStatus();

  useEffect(() => {
    void loadDisk();
    void loadLastScan();
    void initUpdate();
  }, [loadDisk, loadLastScan, initUpdate]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") void PanelService.PanelAction("close");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const scanning = state === "scanning";
  const pct = progress?.total ? Math.min(100, Math.round((progress.done * 100) / progress.total)) : 0;
  const updateAvailable = updateStatus?.state === "found" || updateStatus?.state === "ready";
  const reclaimable = summary?.reclaimableBytes ?? 0;
  const disk: DiskInfo = headerDisk
    ? { ...headerDisk, reclaimableBytes: reclaimable }
    : { ...EMPTY_DISK, reclaimableBytes: reclaimable };

  // 图标行格子窄，标签用短词；完整名称放 aria-label，不用 title（原生 tooltip 会盖住相邻项）。
  const quickActions = [
    { icon: RefreshCw, label: t("扫描"), name: t("扫描"), onClick: () => void startScan() },
    { icon: Sparkles, label: t("清理"), name: t("一键清理选中项"), onClick: () => act("clean") },
    { icon: History, label: t("历史"), name: t("空间变化历史"), onClick: () => act("history") },
    { icon: SettingsIcon, label: t("设置"), name: t("设置"), onClick: () => act("settings") },
    { icon: ExternalLink, label: t("官网"), name: t("官网"), onClick: () => void openExternal(OFFICIAL_SITE_URL) },
  ];

  const schedules: { value: string; label: string }[] = [
    { value: "", label: t("关闭") },
    { value: "daily", label: t("每天") },
    { value: "weekly", label: t("每周") },
    { value: "monthly", label: t("每月") },
  ];
  const setSchedule = (value: string) => {
    updateSetting("autoClean", value !== "");
    if (value) updateSetting("autoCleanSchedule", value as Settings["autoCleanSchedule"]);
  };

  // 「概览」标签末尾追加的缓存状态卡：可回收量与磁盘分段条，全部来自后端扫描结果。
  const overviewExtra = (
    <div className="card mt-3 rounded-xl border border-border bg-surface-2/30 p-2.5">
      <div className="flex items-center justify-between">
        <span className="text-md font-medium">{t("缓存状态")}</span>
        <span className="rounded-full bg-accent-soft px-2 py-0.5 text-2xs text-accent">
          {scanning ? t("扫描中") : t("已就绪")}
        </span>
      </div>
      <div className="mt-2 flex items-end justify-between gap-2">
        <div>
          <div className="tabular text-2xl font-semibold leading-none">{formatBytes(reclaimable)}</div>
          <div className="mt-1 text-xs text-text-muted">{t("可回收")}</div>
        </div>
        <div className="text-right text-xs text-text-secondary">
          {headerDisk ? `${t("可用")} ${formatBytes(headerDisk.freeBytes)}` : "—"}
          <div className="text-text-muted">{t("磁盘")} {headerDisk ? formatBytes(disk.totalBytes) : "—"}</div>
        </div>
      </div>
      <DiskSegmentsBar
        d={diskBreakdown(disk, summary?.sources)}
        accentOnly
        showFreeLabel={false}
        className="mt-2 h-2"
      />
      {scanning && (
        <div className="mt-2">
          <div className="flex items-baseline justify-between gap-2 text-xs">
            <span className="truncate text-text-secondary">{progress?.current || t("准备中…")}</span>
            <span className="tabular font-medium text-accent">{progress?.total ? `${pct}%` : "…"}</span>
          </div>
          <div className="mt-1 h-1.5 overflow-hidden rounded-full bg-surface-2">
            <div className="h-full rounded-full bg-accent transition-[width] duration-300" style={{ width: `${pct}%` }} />
          </div>
        </div>
      )}
    </div>
  );

  // 「定时」标签：清理完成通知开关与定时清理频率，设置改动走 settingsStore 持久化。
  const scheduleContent = (
    <div className="rounded-xl border border-border bg-surface-2/30 p-2.5">
      <div className="flex items-center justify-between gap-2">
        <div>
          <div className="text-md">{t("清理完成通知")}</div>
          <div className="text-xs text-text-muted">{t("后台任务结束时提醒")}</div>
        </div>
        <Switch
          checked={settings.notifyOnComplete}
          onChange={(v) => updateSetting("notifyOnComplete", v)}
          label={t("清理完成通知")}
        />
      </div>
      <div className="mt-2 text-xs text-text-muted">{t("定时清理")}</div>
      <div className="mt-1.5 grid grid-cols-4 gap-1.5">
        {schedules.map((s) => {
          // 互斥：定时关闭时只有「关闭」选中；开启时只有当前频率选中，
          // 避免出现 autoClean=false 但残留频率值导致两项同时高亮。
          const active = settings.autoClean
            ? s.value !== "" && settings.autoCleanSchedule === s.value
            : s.value === "";
          return (
            <button
              key={s.label}
              type="button"
              onClick={() => setSchedule(s.value)}
              className={`focus-ring interactive rounded-lg border px-1 py-1 text-2xs ${
                active ? "border-transparent bg-accent text-white" : "border-border bg-surface text-text-secondary hover:bg-surface-2"
              }`}
            >
              {s.label}
            </button>
          );
        })}
      </div>
    </div>
  );

  return (
    <div className="tray-panel flex h-full w-full flex-col bg-[var(--bg)] text-text">
      {/* 固定头部：横幅、品牌与快捷动作，不随正文滚动。 */}
      <div className="shrink-0 p-3 pb-2">
        {/* 顶部横幅：更新状态为真实后端状态；无更新时展示实时的可回收量。 */}
        <div
          className={`flex items-center gap-2.5 rounded-xl px-3 py-2 ${
            updateAvailable ? "bg-accent text-white" : "bg-[var(--dialog-warm)]"
          }`}
        >
          {updateAvailable ? <Download size={18} /> : <Sparkles size={18} className="text-accent" />}
          <div className="min-w-0 flex-1">
            <div className="text-md font-semibold leading-tight">
              {updateAvailable ? t("有可用更新") : t("CachePal 已就绪")}
            </div>
            <div className="truncate text-xs opacity-80">
              {updateAvailable
                ? t("版本 {version}", { version: updateStatus?.latest || updateStatus?.current || "—" })
                : summary
                  ? `${t("可回收")} ${formatBytes(reclaimable)}`
                  : t("尚未扫描 · 打开后开始扫描")}
            </div>
          </div>
          <button
            type="button"
            onClick={() => (updateAvailable ? act("update") : void startScan())}
            className={`focus-ring interactive shrink-0 rounded-full px-3 py-1 text-2xs font-medium ${
              updateAvailable ? "bg-white text-accent" : "bg-accent text-white"
            }`}
          >
            {updateAvailable ? t("更新") : t("扫描")}
          </button>
        </div>

        <div className="flex flex-col items-center py-2">
          <BrandMark variant={scanning ? "sweep" : "breathe"} size={42} />
          <div className="mt-1 text-2xs tracking-wide text-text-muted">CachePal</div>
        </div>

        {/* 固定按钮宽度整行居中：面板 360px，5 个动作居中比铺满留白更均衡。 */}
        <div className="flex justify-center gap-1.5">
          {quickActions.map((a) => (
            <button
              key={a.label}
              type="button"
              aria-label={a.name}
              onClick={a.onClick}
              className="focus-ring interactive flex w-14 shrink-0 flex-col items-center gap-1 rounded-lg border border-border bg-surface-2/40 py-1.5 text-text-secondary hover:border-accent/40 hover:bg-accent-soft hover:text-accent"
            >
              <a.icon size={16} />
              <span className="w-full truncate text-center text-2xs">{a.label}</span>
            </button>
          ))}
        </div>

      </div>

      {/* 正文：随系统状态 tab 切换，「定时」为末尾标签；超出面板高度时区域内滚动。 */}
      <div className="min-h-0 flex-1 overflow-y-auto px-3 pb-3 pt-1">
        <SystemStatusPanel
          sample={sample}
          info={info}
          compact
          overviewExtra={overviewExtra}
          scheduleContent={scheduleContent}
        />
      </div>

      {/* 固定底部：全局动作不随正文滚动。 */}
      <div className="shrink-0 border-t border-border p-3 pt-2.5">
        <div className="grid grid-cols-3 gap-2">
          <Button variant="secondary" size="sm" icon={AppWindow} onClick={() => act("open")}>
            {t("主界面")}
          </Button>
          <Button variant="secondary" size="sm" icon={SettingsIcon} onClick={() => act("settings")}>
            {t("设置")}
          </Button>
          <Button variant="danger" size="sm" icon={Power} onClick={() => act("quit")}>
            {t("退出")}
          </Button>
        </div>
      </div>
    </div>
  );
}
