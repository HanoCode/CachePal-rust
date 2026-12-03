import { useT } from "@/lib/i18n";
import { ScanFx } from "@/components/TaskProgressPanel";

/**
 * 统一的扫描 / 加载态。
 *
 * 设计约定（全应用一致，避免每个页面各写一份 spinner）：
 *
 * - 视觉语言复用 `ScanFx`：点阵网格 + 扫过光带 + 放大镜，颜色全部走主题 token，
 *   明暗主题自动适配，`prefers-reduced-motion` 下自动静止。
 * - 骨架（skeleton）必须模仿该页面加载完成后的真实排版，扫描结束时版面不跳变。
 * - 不确定进度不伪造百分比；只有拿到真实 done/total 时才显示确定进度条。
 * - 已扫描到的数量、当前路径等实时信息一律由调用方传入，组件本身不造假数据。
 *
 * 三种密度：
 * - `panel`：整页主内容区，ScanFx + 骨架行列表（默认）。
 * - `compact`：卡片内嵌区块，仅 ScanFx + 标题 + shimmer。
 * - `inline`：工具栏/副标题旁的小状态，点阵脉冲 + 加载点，不占版面。
 */

type ScanStateTone = "panel" | "compact" | "inline";

export interface ScanStateProps {
  /** 主标题，未给时用默认「正在扫描…」。 */
  title?: string;
  /** 副说明，解释在做什么。 */
  description?: string;
  /** 骨架行数；0 表示不渲染骨架。 */
  rows?: number;
  /** 骨架行的排版：list（整行）/ grid（卡片网格）。 */
  layout?: "list" | "grid";
  tone?: ScanStateTone;
  /** 已知进度时传入，用于确定进度条；缺省为不确定 shimmer。 */
  progress?: { done: number; total: number; current?: string } | null;
  className?: string;
}

/**
 * 整页 / 卡片扫描态。
 *
 * 注意：调用方仍需自己决定「何时显示」——只有真正的首次加载或用户主动
 * 重新扫描时才挂载，避免刷新时闪动。
 */
export function ScanState({
  title,
  description,
  rows = 5,
  layout = "list",
  tone = "panel",
  progress,
  className = "",
}: ScanStateProps) {
  const t = useT();
  const heading = title ?? t("正在扫描");
  const known = Boolean(progress && progress.total > 0);
  const pct = known && progress ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : 0;

  if (tone === "inline") {
    return (
      <span className={`inline-flex items-center gap-1.5 text-xs text-text-muted ${className}`} role="status" aria-live="polite">
        <span className="scan-inline-dots" aria-hidden="true">
          <span />
          <span />
          <span />
        </span>
        <span>{heading}</span>
      </span>
    );
  }

  const body = (
    <>
      <ScanFx />
      <div className="flex items-center justify-center gap-1 text-md font-medium text-text">
        <span className="min-w-0 truncate">{heading}</span>
        <span className="flex shrink-0 text-accent" aria-hidden="true">
          <span className="loading-dot">.</span>
          <span className="loading-dot">.</span>
          <span className="loading-dot">.</span>
        </span>
      </div>
      {description && <p className="mt-1 text-center text-xs text-text-muted">{description}</p>}

      <div className="mt-4">
        {known && progress ? (
          <>
            <div className="mb-1.5 flex items-baseline justify-between gap-3">
              <span className="min-w-0 flex-1 truncate text-xs text-text-secondary">
                {progress.current || heading}
              </span>
              <span className="tabular shrink-0 text-xs font-semibold text-accent">{pct}%</span>
            </div>
            <div
              role="progressbar"
              aria-valuenow={pct}
              aria-valuemin={0}
              aria-valuemax={100}
              className="h-1.5 w-full overflow-hidden rounded-full bg-surface-2"
            >
              <div
                className="relative h-full overflow-hidden rounded-full bg-accent transition-[width] duration-300 ease-out"
                style={{ width: `${pct}%` }}
              >
                <div className="shimmer absolute inset-0" />
              </div>
            </div>
          </>
        ) : (
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-surface-2">
            <div className="shimmer h-full w-full rounded-full" />
          </div>
        )}
      </div>
    </>
  );

  if (tone === "compact") {
    return (
      <div className={`card p-5 ${className}`} role="status" aria-live="polite" aria-busy="true">
        {body}
      </div>
    );
  }

  return (
    <div className={`p-5 ${className}`} role="status" aria-live="polite" aria-busy="true">
      <div className="mx-auto max-w-2xl">
        {body}
        {rows > 0 && <SkeletonRows rows={rows} layout={layout} />}
      </div>
    </div>
  );
}

/**
 * 骨架行：模仿列表 / 网格的真实排版。
 * 错拍脉冲（hub-fx-tile）让多行看起来像被扫描光束依次扫过。
 */
function SkeletonRows({ rows, layout }: { rows: number; layout: "list" | "grid" }) {
  if (layout === "grid") {
    return (
      <div className="mt-5 grid grid-cols-1 gap-3 sm:grid-cols-2" aria-hidden="true">
        {Array.from({ length: rows }).map((_, i) => (
          <div
            key={i}
            className="hub-fx-tile flex items-center gap-3 rounded-lg border border-border bg-surface-2/30 px-3 py-3"
            style={{ animationDelay: `${i * 0.14}s` }}
          >
            <div className="size-9 shrink-0 rounded-lg bg-surface-2" />
            <div className="min-w-0 flex-1 space-y-2">
              <div className="h-3 w-1/2 rounded bg-surface-2" />
              <div className="h-2 w-3/4 rounded bg-surface-2" />
            </div>
          </div>
        ))}
      </div>
    );
  }

  return (
    <div className="mt-5 divide-y divide-border/60 rounded-lg border border-border" aria-hidden="true">
      {Array.from({ length: rows }).map((_, i) => (
        <div
          key={i}
          className="hub-fx-tile flex items-center gap-3 px-4 py-3"
          style={{ animationDelay: `${i * 0.12}s` }}
        >
          <div className="size-4 shrink-0 rounded-[var(--radius-xs)] bg-surface-2" />
          <div className="h-2.5 flex-1 rounded bg-surface-2" style={{ maxWidth: `${72 - i * 9}%` }} />
          <div className="h-2 w-12 shrink-0 rounded bg-surface-2" />
        </div>
      ))}
    </div>
  );
}
