import { useShallow } from "zustand/react/shallow";
import { VirtualList } from "@/components/VirtualList";
import { t } from "@/lib/i18n";
import { useEffect, useState } from "react";
import { useScrollFade } from "@/lib/useScrollFade";
import { Check, X, SkipForward, Loader2, Search, Trash2, Minimize2, Maximize2 } from "lucide-react";
import { useScanStore, type ScanProgress } from "@/stores/scanStore";
import { formatBytes } from "@/lib/format";
import { useTaskStore, type CleanItemState } from "@/stores/taskStore";
import { BrandMark } from "@/components/BrandMark";
import { Button } from "@/components/Button";

/**
 * Full-panel progress UI for scan and clean runs (§6). Rendered over the main
 * content as a card; driven entirely by real backend events.
 *
 * Scan: point-grid + sweeping magnifier + indeterminate shimmer bar + live rule name + done/total.
 * Clean: trash bin tipping over with falling sheets, per-item rows with state icons
 * (spinner → check/skip/x) and a determinate bar; freed bytes count up as the backend reports them.
 */

/** Animated indeterminate shimmer bar (scan). */
function ShimmerBar() {
  return (
    <div className="h-1.5 w-full overflow-hidden rounded-full bg-surface-2">
      <div className="shimmer h-full w-full rounded-full" />
    </div>
  );
}

/**
 * 扫描特效：点阵网格 + 放大镜左右扫过，身后留一道强调色光带。
 * 颜色全部使用 CSS 变量，明暗主题自动适配；减少动效时由全局规则压到几乎静止。
 */
export function ScanFx() {
  return (
    <div
      className="relative mb-3 h-24 overflow-hidden rounded-lg border border-border bg-surface-2/40"
      aria-hidden="true"
    >
      <div className="scan-fx-dots absolute inset-0" />
      <div className="scan-fx-beam absolute inset-y-0" />
      <Search
        size={28}
        strokeWidth={2.25}
        className="scan-fx-lens absolute top-1/2 -translate-y-1/2 text-accent"
      />
    </div>
  );
}

/**
 * 清理特效：垃圾桶向前倾倒，纸片从桶口掉落并淡出，循环播放。
 * 动画错开延迟，使纸片连续地从桶口倒出。
 */
function TrashFx() {
  return (
    <div
      className="relative mb-3 flex h-24 items-end justify-center overflow-hidden rounded-lg border border-border bg-surface-2/40"
      aria-hidden="true"
    >
      <span
        className="trash-fx-paper absolute bottom-12 left-1/2 h-3 w-2.5 rounded-sm bg-border-strong"
        style={{ ["--dx" as string]: "-14px", animationDelay: "0.5s" }}
      />
      <span
        className="trash-fx-paper absolute bottom-12 left-1/2 h-3 w-2.5 rounded-sm bg-border-strong"
        style={{ ["--dx" as string]: "6px", animationDelay: "0.8s" }}
      />
      <span
        className="trash-fx-paper absolute bottom-12 left-1/2 h-3 w-2.5 rounded-sm bg-border-strong"
        style={{ ["--dx" as string]: "16px", animationDelay: "1.1s" }}
      />
      <div className="trash-fx-can relative mb-3 flex h-14 w-14 items-center justify-center text-accent">
        <Trash2 size={40} strokeWidth={2} />
      </div>
    </div>
  );
}

function StateIcon({ state }: { state: CleanItemState }) {
  if (state === "cleaning")
    return <Loader2 size={14} className="animate-spin text-accent" />;
  if (state === "deleted") return <Check size={14} className="text-regenerable" />;
  if (state === "skipped") return <SkipForward size={14} className="text-text-muted" />;
  if (state === "failed") return <X size={14} className="text-destructive" />;
  // pending: hollow ring
  return <span className="h-3.5 w-3.5 rounded-full border border-border-strong" />;
}

/** 数字逐位滚动：数值变化时该位重新播放入场动画，形成跳动效果。 */
function RollingNumber({ value }: { value: number }) {
  const text = String(value);
  return (
    <span className="tabular inline-flex">
      {text.split("").map((ch, i) => (
        <span key={`${i}-${ch}`} className="count-roll">
          {ch}
        </span>
      ))}
    </span>
  );
}

/** 把秒数格式化为中文时长，如“45 秒”“2 分 05 秒”。 */
function formatDuration(sec: number): string {
  const s = Math.max(0, Math.round(sec));
  if (s < 60) return t("{n} 秒", { n: s });
  return t("{m} 分 {s} 秒", { m: Math.floor(s / 60), s: String(s % 60).padStart(2, "0") });
}

/**
 * 已用耗时。独立成叶子组件并自持 1 秒计时器：
 * 计时状态若放在父组件（ScanMeter），每秒会让整个进度区连同
 * RollingNumber 与进度条一起重渲染，而它们只依赖 progress。
 */
function ElapsedTime({ startedAt, complete }: { startedAt: number | null; complete: boolean }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!startedAt || complete) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [startedAt, complete]);

  const elapsed = startedAt ? Math.max(0, (now - startedAt) / 1000) : 0;
  return (
    <div>
      {t("已用")} {formatDuration(elapsed)}
    </div>
  );
}

/**
 * 扫描进度区：大号百分比逐位跳动，并显示已用时间。
 * 剩余时间估算不准（规则耗时不均），只保留已用耗时。
 */
function ScanMeter({ progress, startedAt }: { progress: ScanProgress; startedAt: number | null }) {
  const complete = progress.total > 0 && progress.done >= progress.total;

  const { done, total } = progress;
  const known = total > 0;
  const pct = known ? Math.min(100, Math.round((done / total) * 100)) : 0;

  return (
    <div className="rounded-xl border border-border bg-surface-2/50 p-4">
      <div className="mb-3 flex items-end justify-between gap-4">
        <div className="flex items-baseline gap-0.5 leading-none">
          <span className="text-3xl font-semibold text-accent">
            {known ? <RollingNumber value={pct} /> : "—"}
          </span>
          {known && <span className="text-md font-medium text-accent">%</span>}
        </div>
        <div className="tabular text-right text-xs text-text-muted">
          <ElapsedTime startedAt={startedAt} complete={complete} />
        </div>
      </div>
      {known ? (
        <div
          role="progressbar"
          aria-valuenow={pct}
          aria-valuemin={0}
          aria-valuemax={100}
          className="h-2 w-full overflow-hidden rounded-full bg-surface"
        >
          <div
            className="relative h-full overflow-hidden rounded-full bg-accent transition-[width] duration-300 ease-out"
            style={{ width: `${pct}%` }}
          >
            <div className="shimmer absolute inset-0" />
          </div>
        </div>
      ) : (
        <ShimmerBar />
      )}
    </div>
  );
}

export function ScanProgressPanel() {
  const progress = useScanStore((s) => s.progress);
  const startedAt = useScanStore((s) => s.startedAt);
  const setBackground = useScanStore((s) => s.setBackground);
  const cancelScan = useScanStore((s) => s.cancelScan);
  const cancelling = useScanStore((s) => s.cancelling);
  if (!progress) return null;

  return (
    <div className="card p-5">
      <div className="mb-3 flex items-center justify-between gap-2">
        <span className="flex items-center gap-2 text-md font-medium">
          <BrandMark variant="sweep" size={40} />
          {t("正在分析可清理内容")}
          <span className="flex text-accent" aria-hidden="true">
            <span className="loading-dot">.</span>
            <span className="loading-dot">.</span>
            <span className="loading-dot">.</span>
          </span>
        </span>
        <span className="tabular shrink-0 whitespace-nowrap text-xs text-text-muted">
          <RollingNumber value={progress.done} />/{progress.total || "…"}
        </span>
        <div className="flex shrink-0 items-center gap-1">
          <Button
            variant="ghost"
            size="sm"
            icon={Minimize2}
            onClick={() => setBackground(true)}
            aria-label={t("后台运行")}
          >
            {t("后台运行")}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            icon={X}
            disabled={cancelling}
            onClick={() => void cancelScan()}
            aria-label={t("取消扫描")}
          >
            {cancelling ? t("取消中…") : t("取消扫描")}
          </Button>
        </div>
      </div>
      <ScanFx />
      <div className="mb-3 truncate text-sm text-text-secondary">{progress.current}</div>
      <div className="mb-3 flex flex-wrap gap-x-4 gap-y-1 text-xs text-text-muted">
        <span>{t("已检查")} <b className="tabular text-text-secondary">{progress.filesChecked.toLocaleString()}</b> {t("个文件/文件夹")}</span>
        <span>{t("已扫描")} <b className="tabular text-text-secondary">{formatBytes(progress.bytesScanned)}</b></span>
      </div>
      <ScanMeter progress={progress} startedAt={startedAt} />
    </div>
  );
}

/** 收起进度面板后的紧凑条：提示扫描仍在后台进行，可随时展开。 */
export function ScanBackgroundBar() {
  const progress = useScanStore((s) => s.progress);
  const setBackground = useScanStore((s) => s.setBackground);
  const cancelScan = useScanStore((s) => s.cancelScan);
  const cancelling = useScanStore((s) => s.cancelling);
  if (!progress) return null;
  const known = progress.total > 0;
  const pct = known ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : null;

  return (
    <div className="card flex items-center gap-3 p-3">
      <Loader2 size={16} className="animate-spin text-accent" />
      <span className="shrink-0 text-sm font-medium">{t("后台扫描中")}</span>
      <span className="tabular truncate text-xs text-text-muted">
        {pct === null ? progress.current : `${pct}% · ${progress.done}/${progress.total}`}
      </span>
      <div className="flex-1" />
      <Button variant="ghost" size="sm" icon={Maximize2} onClick={() => setBackground(false)}>
        {t("查看进度")}
      </Button>
      <Button variant="secondary" size="sm" icon={X} disabled={cancelling} onClick={() => void cancelScan()}>
        {cancelling ? t("取消中…") : t("取消扫描")}
      </Button>
    </div>
  );
}

export function CleanProgressPanel() {
  const { items, processed, total, currentLabel, phase } = useTaskStore(useShallow((s) => ({ items: s.items, processed: s.processed, total: s.total, currentLabel: s.currentLabel, phase: s.phase })));
  const scrollRef = useScrollFade<HTMLDivElement>();
  if (phase !== "cleaning") return null;
  const pct = total > 0 ? Math.round((processed / total) * 100) : 0;
  const doneCount = items.filter((i) => i.state !== "pending" && i.state !== "cleaning").length;

  return (
    <div className="card p-5">
      <div className="mb-3 flex items-center justify-between">
        <span className="flex items-center gap-2 text-md font-medium">
          <BrandMark variant="sweep" size={24} />
          {t("正在清理…")} <span className="text-text-secondary">{currentLabel}</span>
        </span>
        <span className="tabular text-xs text-text-muted">
          {doneCount}/{total}
        </span>
      </div>

      <TrashFx />

      <div
        role="progressbar"
        aria-valuenow={processed}
        aria-valuemin={0}
        aria-valuemax={total}
        className="mb-4 h-1.5 w-full overflow-hidden rounded-full bg-surface-2"
      >
        <div
          className="h-full rounded-full bg-accent transition-[width] duration-300 ease-out"
          style={{ width: `${pct}%` }}
        />
      </div>

      {/* Per-item live list — max height + scroll for long selections */}
      <div ref={scrollRef} className="scroll-fade max-h-56 space-y-1 overflow-auto pr-1">
        <VirtualList items={items} itemKey={(it) => it.ruleId} label={t("清理进度")} estimateSize={36} maxHeight={224} renderItem={(it) => (
          <div
            key={it.ruleId}
            className="flex items-center gap-2.5 rounded-md px-2 py-1.5 text-sm hover:bg-surface-2/60"
          >
            <StateIcon state={it.state} />
            <span
              className={`flex-1 truncate ${
                it.state === "pending"
                  ? "text-text-muted"
                  : it.state === "cleaning"
                    ? "text-text font-medium"
                    : "text-text-secondary"
              }`}
            >
              {it.name}
            </span>
            {it.state === "deleted" && (
              <span className="text-2xs text-regenerable">{t("已删除")}</span>
            )}
            {it.state === "skipped" && (
              <span className="text-2xs text-text-muted">{t("已跳过")}</span>
            )}
            {it.state === "failed" && (
              <span className="text-2xs text-destructive">{t("失败")}</span>
            )}
          </div>
        )} />
      </div>
    </div>
  );
}
