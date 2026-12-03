import { t } from "@/lib/i18n";
import { Clock, TrendingDown, Layers, FolderOpen } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { ScanSummary } from "@/services/types";
import { formatBytes, formatScanTime } from "@/lib/format";
import { TriStateCheckbox } from "@/components/TriStateCheckbox";

/**
 * Purrge 式三联 KPI 卡：上次扫描 / 已帮你腾出 / 来源数。
 * 统一卡片高度与排版：小图标 + 灰标签 + 大数字（tabular）+ 副文案。
 */
/**
 * selectedBytes 为当前选择（含手动勾选）实际占用的字节数，由调用方计算后传入。
 * 不再使用后端的 defaultChecked，否则手动勾选后数字会对不上。
 */
export function StatCards({
  summary,
  selectedBytes,
}: {
  summary: ScanSummary;
  selectedBytes: number;
}) {
  return (
    <div className="grid grid-cols-3 gap-3">
      <Stat
        icon={Clock}
        label={t("上次扫描")}
        value={formatScanTime(summary.scannedAt)}
        sub={t("{n} 个来源 · 可清理 {b}", { n: summary.sources.length, b: formatBytes(summary.reclaimableBytes) })}
      />
      <Stat
        icon={TrendingDown}
        label={t("勾选后可腾出")}
        value={formatBytes(selectedBytes)}
        accent
        sub={t("勾选项将移入废纸篓，可撤销")}
      />
      <Stat
        icon={Layers}
        label={t("扫描来源")}
        value={`${summary.sources.length}`}
        sub={t("规则驱动的真实文件系统扫描")}
      />
    </div>
  );
}

function Stat({
  icon: Icon,
  label,
  value,
  sub,
  accent,
}: {
  icon: LucideIcon;
  label: string;
  value: string;
  sub: string;
  accent?: boolean;
}) {
  return (
    <div className="card p-4">
      <div className="mb-2 flex items-center gap-1.5 text-xs text-text-muted">
        <Icon size={13} />
        {label}
      </div>
      <div
        className={`stat-number tabular text-2xl tabular-nums ${accent ? "text-accent" : ""}`}
      >
        {value}
      </div>
      <div className="mt-1 truncate text-2xs text-text-muted">{sub}</div>
    </div>
  );
}

/**
 * 大头条目：三态勾选框 + 徽章 + 名称 + 路径 + 比例条 + 大小。
 * 勾选框与打开区域是两个独立控件（不能把复选框嵌进按钮里），
 * 点击名称区域打开审查页，点击复选框只改变选择。
 */
export function TopSourceRow({
  name,
  path,
  badge,
  badgeTone,
  bytes,
  share,
  checked,
  indeterminate,
  disabled,
  onToggle,
  onOpen,
}: {
  name: string;
  path: string;
  badge: string;
  badgeTone: "safe" | "review";
  bytes: number;
  /** 占最大项的比例 0..1，用于 meter 条。 */
  share: number;
  checked: boolean;
  indeterminate: boolean;
  disabled: boolean;
  onToggle: () => void;
  onOpen: () => void;
}) {
  return (
    <div className="group flex w-full items-center gap-3 border-b border-border px-4 py-3 last:border-b-0 hover:bg-surface-2/60">
      <TriStateCheckbox
        checked={checked}
        indeterminate={indeterminate}
        disabled={disabled}
        onChange={onToggle}
        label={t("勾选 {n}", { n: name })}
      />
      <button
        type="button"
        onClick={onOpen}
        className="icon-tilt focus-ring interactive flex min-w-0 flex-1 items-center gap-3 rounded-md text-left"
      >
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="truncate text-md font-medium">{name}</span>
            <span
              className={`inline-flex h-[18px] shrink-0 items-center rounded-full px-1.5 text-2xs font-medium ${
                badgeTone === "safe"
                  ? "bg-regenerable-soft text-regenerable"
                  : "bg-redownload-soft text-redownload"
              }`}
            >
              {badge}
            </span>
          </div>
          <div className="mt-0.5 flex items-center gap-1 truncate font-mono text-2xs text-text-muted">
            {path}
            <FolderOpen size={10} className="shrink-0 opacity-0 transition-opacity group-hover:opacity-100" />
          </div>
        </div>
        {/* meter 比例条：宽度即该项占最大项的比例。 */}
        <div className="hidden h-1 w-28 shrink-0 overflow-hidden rounded-full bg-surface-2 sm:block">
          <div
            className={`h-full rounded-full ${badgeTone === "safe" ? "bg-regenerable" : "bg-redownload"}`}
            style={{ width: `${Math.max(4, share * 100)}%` }}
          />
        </div>
        <span className="tabular w-20 shrink-0 text-right text-md font-medium tabular-nums">
          {formatBytes(bytes)}
        </span>
      </button>
    </div>
  );
}
