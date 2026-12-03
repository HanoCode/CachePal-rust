/**
 * 胶囊分段选择器（受控，单选）。
 * 选项等宽铺满容器；选中态由外部 value 决定，高亮块随选中项平滑移动。
 * 容器宽度变化（窗口缩放、弹窗尺寸变化）时会重新测量高亮块位置。
 * 支持方向键 / Home / End 切换，遵循 tablist 的键盘约定。
 */
import { useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";

export interface PillTabItem {
  key: string;
  label: string;
}

export function UxPillTabs({
  items,
  value,
  onChange,
  label,
}: {
  items: PillTabItem[];
  value: string;
  onChange: (key: string) => void;
  /** 无障碍名称，描述这组选项的用途。 */
  label: string;
}) {
  const containerRef = useRef<HTMLDivElement>(null);
  const buttons = useRef(new Map<string, HTMLButtonElement>());
  const [pill, setPill] = useState<{ left: number; width: number } | null>(null);

  // 测量当前选中项相对容器的位置与宽度。
  const measure = () => {
    const el = buttons.current.get(value);
    if (el) setPill({ left: el.offsetLeft, width: el.offsetWidth });
  };

  // 选中项或选项集合变化时重新测量。
  useLayoutEffect(() => {
    measure();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [value, items]);

  // 容器尺寸变化时重新测量，避免窗口缩放后高亮块错位。
  useLayoutEffect(() => {
    const el = containerRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => measure());
    ro.observe(el);
    return () => ro.disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [value, items]);

  const handleKeyDown = (e: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const last = items.length - 1;
    let next: number | null = null;
    if (e.key === "ArrowRight") next = index === last ? 0 : index + 1;
    else if (e.key === "ArrowLeft") next = index === 0 ? last : index - 1;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = last;
    if (next === null) return;
    e.preventDefault();
    const key = items[next].key;
    onChange(key);
    buttons.current.get(key)?.focus();
  };

  return (
    <div
      ref={containerRef}
      role="tablist"
      aria-label={label}
      className="relative flex w-full gap-1 rounded-lg border border-border bg-surface-2 p-1"
    >
      {pill && (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute bottom-1 top-1 rounded-md bg-surface shadow-sm transition-[left,width] duration-300 ease-out"
          style={{ left: pill.left, width: pill.width }}
        />
      )}
      {items.map((item, i) => {
        const active = item.key === value;
        return (
          <button
            key={item.key}
            ref={(el) => {
              if (el) buttons.current.set(item.key, el);
              else buttons.current.delete(item.key);
            }}
            type="button"
            role="tab"
            aria-selected={active}
            tabIndex={active ? 0 : -1}
            onClick={() => onChange(item.key)}
            onKeyDown={(e) => handleKeyDown(e, i)}
            className={`focus-ring relative z-10 h-[var(--control-h-sm)] min-w-0 flex-1 truncate whitespace-nowrap rounded-md px-2 text-2xs font-medium transition-colors ${
              active ? "text-accent" : "text-text-secondary hover:text-text"
            }`}
          >
            {item.label}
          </button>
        );
      })}
    </div>
  );
}
