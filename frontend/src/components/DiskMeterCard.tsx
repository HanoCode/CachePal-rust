import { t } from "@/lib/i18n";
import { useMemo } from "react";
import type { ScanSummary } from "@/services/types";
import { diskBreakdown, formatBytes, type DiskBreakdown } from "@/lib/format";
import { useSettingsStore } from "@/stores/settingsStore";

/**
 * 主题色阶梯：四段同色相、浓度递减，全部随主题切换。
 * 混入 --surface 而非写死颜色，浅色/深色都能保持对比度。
 */
const SEG_COLORS = {
  safe: "var(--accent)",
  review: "color-mix(in srgb, var(--accent) 72%, var(--surface))",
  other: "color-mix(in srgb, var(--accent) 44%, var(--surface))",
  free: "color-mix(in srgb, var(--accent) 16%, var(--surface))",
} as const;

/** 四段磁盘比例条：可清理 / 需决定 / 其他已用 / 可用（macOS 存储条式样）。 */
export function DiskSegmentsBar({
  d,
  className = "h-3",
  showFreeLabel = true,
  accentOnly = false,
}: {
  d: DiskBreakdown;
  className?: string;
  showFreeLabel?: boolean;
  /** 顶栏用：整条只显示主题色的已用占比，不区分四段。 */
  accentOnly?: boolean;
}) {
  const seg = (n: number) => `${Math.max(0, (n / d.totalBytes) * 100)}%`;
  if (accentOnly) {
    return (
      <div
        className={`w-full overflow-hidden rounded-full bg-surface-2 ${className}`}
        role="img"
        aria-label={`${t("已使用")} ${formatBytes(d.usedBytes)} / ${formatBytes(d.totalBytes)}`}
      >
        <div className="h-full bg-accent" style={{ width: seg(d.usedBytes) }} />
      </div>
    );
  }
  return (
    <div
      className={`flex w-full overflow-hidden rounded-full bg-surface-2 ${className}`}
      role="img"
      aria-label={`${t("已使用")} ${formatBytes(d.usedBytes)} / ${formatBytes(d.totalBytes)}`}
    >
      <div className="h-full" style={{ width: seg(d.safeBytes), background: SEG_COLORS.safe }} />
      <div className="h-full" style={{ width: seg(d.reviewBytes), background: SEG_COLORS.review }} />
      <div className="h-full" style={{ width: seg(d.otherBytes), background: SEG_COLORS.other }} />
      <div
        className="flex h-full min-w-0 items-center justify-end overflow-hidden px-2 text-2xs tabular font-medium text-text-secondary"
        style={{ width: seg(d.freeBytes), background: SEG_COLORS.free }}
      >
        {showFreeLabel && <span className="truncate">{formatBytes(d.freeBytes)}</span>}
      </div>
    </div>
  );
}

/**
 * 概览磁盘状态卡（macOS 存储式样）：磁盘名 + 已用/总量 + 四段比例条 + 图例。
 * 数据全部来自后端 DTO；分段口径与勾选语义一致。
 */
export function DiskMeterCard({ summary }: { summary: ScanSummary }) {
  const { disk, sources } = summary;
  const d = useMemo(() => diskBreakdown(disk, sources), [disk, sources]);

  const lowGb = useSettingsStore((st) => st.settings.lowDiskThresholdGb);
  const low = disk.freeBytes < lowGb * 1024 * 1024 * 1024;

  return (
    <div className="card p-5">
      {/* 头部：磁盘名 + 已使用 X/Y（macOS 存储设置口径）。 */}
      <div className="mb-1 flex items-baseline justify-between gap-3">
        <span className="truncate text-md font-medium">{disk.label}</span>
        <span className="tabular shrink-0 text-xs text-text-secondary">
          {t("已使用")} {formatBytes(d.usedBytes)}/{formatBytes(d.totalBytes)}
        </span>
      </div>
      <div className="mb-4 flex items-center gap-1.5 text-xs">
        <span
          className={`inline-block h-1.5 w-1.5 rounded-full ${low ? "bg-destructive" : "bg-regenerable"}`}
        />
        <span className={low ? "font-medium text-destructive" : "text-text-muted"}>
          {low ? t("低于提醒线 {n} GB", { n: lowGb }) : t("空间充足")}
        </span>
        <span className="ml-auto text-text-muted">{t("按今天的扫描估算")}</span>
      </div>

      <DiskSegmentsBar d={d} className="h-7" />

      {/* 图例：色块 + 名称 + 数值。 */}
      <div className="mt-3 flex flex-wrap items-center gap-x-5 gap-y-1.5 text-xs">
        <Legend color={SEG_COLORS.safe} label={t("可直接清理")} value={d.safeBytes} />
        <Legend color={SEG_COLORS.review} label={t("需你决定")} value={d.reviewBytes} />
        <Legend color={SEG_COLORS.other} label={t("其他已用")} value={d.otherBytes} />
        <Legend color={SEG_COLORS.free} label={t("可用")} value={d.freeBytes} bordered />
      </div>
    </div>
  );
}

function Legend({
  color,
  label,
  value,
  bordered = false,
}: {
  color: string;
  label: string;
  value: number;
  bordered?: boolean;
}) {
  return (
    <span className="inline-flex items-center gap-1.5">
      <span
        className={`inline-block h-2 w-2 rounded-[var(--radius-xs)] ${bordered ? "border border-border" : ""}`}
        style={{ background: color }}
      />
      <span className="text-text-secondary">{label}</span>
      <span className="tabular font-medium text-text">{formatBytes(value)}</span>
    </span>
  );
}
