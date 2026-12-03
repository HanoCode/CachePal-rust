import type { ReactNode, Ref } from "react";

/**
 * 工具页统一框架（基准：系统优化页）。
 *
 * 三段式固定几何：header 固定 → 内容卡片固定高度（toolbar 固定 / body 滚动）→ footer 固定。
 * 各工具页只提供内容、工具条与操作，不再各自发明 header / 滚动容器 / 底栏尺寸。
 */
export function ToolPageShell({
  title,
  subtitle,
  actions,
  toolbar,
  children,
  footer,
  divided = true,
  bodyRef,
  bodyClassName = "",
  className = "",
}: {
  title: string;
  subtitle?: ReactNode;
  actions?: ReactNode;
  toolbar?: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
  /** body 直接子元素是否为列表行；表格页传 false。 */
  divided?: boolean;
  bodyRef?: Ref<HTMLDivElement>;
  bodyClassName?: string;
  className?: string;
}) {
  return (
    <div className={`flex min-h-0 flex-1 flex-col bg-surface-2/20 ${className}`}>
      <header className="flex shrink-0 items-center justify-between gap-4 border-b border-border bg-surface px-6 py-4">
        <div className="min-w-0">
          <h1 className="text-lg font-semibold">{title}</h1>
          {subtitle && <p className="mt-1 text-xs text-text-muted">{subtitle}</p>}
        </div>
        {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
      </header>

      <div className="mx-5 my-4 flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl border border-border bg-surface shadow-sm">
        {toolbar && <div className="flex shrink-0 flex-wrap items-center gap-1 border-b border-border px-4 py-2.5">{toolbar}</div>}
        <div ref={bodyRef} className={`scroll-fade flex min-h-0 flex-1 flex-col overflow-auto [&>*]:shrink-0 ${divided ? "divide-y divide-border/70" : ""} ${bodyClassName}`}>
          {children}
        </div>
      </div>

      {footer && (
        <footer className="flex shrink-0 items-center justify-between gap-4 border-t border-border bg-surface px-6 py-3.5">
          {footer}
        </footer>
      )}
    </div>
  );
}

/* ── 统一样式：所有工具页共用同一套组件尺寸 ───────────────────────────── */

/** 列表行基础尺寸：76px 最小高度、20px 横向内边距。flex 与 grid 行共用。 */
export const toolRowBase = "min-h-[76px] px-5 py-3.5 transition-colors hover:bg-surface-2/35";

/** 常规 flex 列表行。 */
export const toolRowClass = `flex ${toolRowBase} items-center gap-4`;

/** 行图标容器：32px 圆角方块。 */
export const toolIconClass = "flex size-8 shrink-0 items-center justify-center rounded-lg";

/** 分类 / 筛选 tab。 */
export function toolTabClass(active: boolean): string {
  return `rounded-lg px-3 py-2 text-xs transition-colors ${active ? "bg-accent-soft font-medium text-accent" : "text-text-secondary hover:bg-surface-2"}`;
}

/** 行状态文案；active 时高亮。 */
export function toolStatusClass(active = false): string {
  return `hidden text-xs sm:inline ${active ? "text-accent" : "text-text-muted"}`;
}

/** 空结果占位（内容区内部，不撑破固定高度）。 */
export function toolEmptyClass(): string {
  return "px-5 py-16 text-center text-sm text-text-muted";
}
