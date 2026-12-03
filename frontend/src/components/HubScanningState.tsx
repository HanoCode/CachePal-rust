import { useT } from "@/lib/i18n";
import { useScanStore } from "@/stores/scanStore";
import { BrandMark } from "@/components/BrandMark";

/** 装饰用的分组卡与条目数，呼应汇总页「分组 → 来源」的结构。 */
const TILES = [0, 1, 2, 3];
const ROWS = [0, 1, 2];

/**
 * 缓存汇总页专属扫描态：分组卡片汇入动效 + 真实扫描进度。
 * 与概览页 ScanFx（点阵网格 + 左右扫过的放大镜）完全不同的视觉语言。
 * 数据全部来自后端 task:scan:progress 事件，不做假进度。
 */
export function HubScanningState() {
  const t = useT();
  const progress = useScanStore((s) => s.progress);

  const done = progress?.done ?? 0;
  const total = progress?.total ?? 0;
  const known = total > 0;
  const pct = known ? Math.min(100, Math.round((done / total) * 100)) : 0;
  const current = progress?.current || t("准备中…");

  return (
    <div className="flex flex-1 flex-col items-center justify-center p-6">
      <div className="card w-full max-w-2xl p-6">
        {/* 头部：标题 + 加载点 + 已扫描规则数 */}
        <div className="flex items-center justify-between gap-4">
          <span className="flex items-center gap-2 text-md font-medium">
            <BrandMark variant="sweep" size={22} />
            {t("正在汇总缓存来源")}
            <span className="flex text-accent" aria-hidden="true">
              <span className="loading-dot">.</span>
              <span className="loading-dot">.</span>
              <span className="loading-dot">.</span>
            </span>
          </span>
          <span className="tabular shrink-0 text-xs text-text-muted">
            {known ? `${done}/${total}` : "…"}
          </span>
        </div>

        {/* 分组卡汇入：4 张卡错拍高亮，卡内条目从上方落入后淡出，循环。 */}
        <div className="my-5 grid grid-cols-2 gap-3 sm:grid-cols-4" aria-hidden="true">
          {TILES.map((tile) => (
            <div
              key={tile}
              className="hub-fx-tile rounded-lg border border-border bg-surface-2/40 p-2.5"
              style={{ animationDelay: `${tile * 0.4}s` }}
            >
              <div className="mb-2 h-1.5 w-1/2 rounded-full bg-border-strong" />
              <div className="flex flex-col gap-1.5">
                {ROWS.map((row) => (
                  <span
                    key={row}
                    className="hub-fx-item flex items-center gap-1.5 rounded-md bg-surface px-1.5 py-1"
                    style={{ animationDelay: `${tile * 0.22 + row * 0.16}s` }}
                  >
                    <span className="h-2 w-2 shrink-0 rounded-[var(--radius-xs)] bg-accent" />
                    <span className="h-1.5 flex-1 rounded-full bg-border" />
                  </span>
                ))}
              </div>
            </div>
          ))}
        </div>

        {/* 当前规则名 + 百分比 */}
        <div className="mb-2 flex items-baseline justify-between gap-3">
          <span className="min-w-0 flex-1 truncate text-sm text-text-secondary">{current}</span>
          <span className="tabular shrink-0 text-lg font-semibold text-accent">
            {known ? `${pct}%` : "—"}
          </span>
        </div>

        {/* 真实进度条；total 未知时走不定态 shimmer。 */}
        <div
          role="progressbar"
          aria-valuenow={known ? pct : undefined}
          aria-valuemin={0}
          aria-valuemax={100}
          className="h-2 w-full overflow-hidden rounded-full bg-surface-2"
        >
          {known ? (
            <div
              className="relative h-full overflow-hidden rounded-full bg-accent transition-[width] duration-300 ease-out"
              style={{ width: `${pct}%` }}
            >
              <div className="shimmer absolute inset-0" />
            </div>
          ) : (
            <div className="shimmer h-full w-full rounded-full" />
          )}
        </div>

        <p className="mt-3 text-center text-2xs text-text-muted">
          {t("按来源归类，扫描完成后即可逐项勾选")}
        </p>
      </div>
    </div>
  );
}
