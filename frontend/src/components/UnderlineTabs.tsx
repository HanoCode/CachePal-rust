/**
 * 下划线式 tab 切换条（受控，单选）。
 * 选中态为底部一条下划线，切换时指示器平滑滑动到新位置；
 * 容器宽度变化（面板缩放、语言切换）时重新测量，避免错位。
 * 支持方向键 / Home / End 切换，遵循 tablist 的键盘约定。
 */
import { useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";

export interface UnderlineTabItem {
  key: string;
  label: string;
}

export function UnderlineTabs({
  items,
  value,
  onChange,
  label,
}: {
  items: UnderlineTabItem[];
  value: string;
  onChange: (key: string) => void;
  /** 无障碍名称，描述这组选项的用途。 */
  label: string;
}) {
  const listRef = useRef<HTMLDivElement>(null);
  const buttons = useRef(new Map<string, HTMLButtonElement>());
  const [underline, setUnderline] = useState<{ left: number; width: number } | null>(null);

  // 测量当前选中项相对容器的位置与宽度。
  const measure = () => {
    const el = buttons.current.get(value);
    if (el) setUnderline({ left: el.offsetLeft, width: el.offsetWidth });
  };

  // 选中项或选项集合变化时重新测量。
  useLayoutEffect(() => {
    measure();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [value, items]);

  // 容器尺寸变化时重新测量，避免面板缩放后下划线错位。
  useLayoutEffect(() => {
    const el = listRef.current;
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
    onChange(items[next].key);
    buttons.current.get(items[next].key)?.focus();
  };

  return (
    <div
      ref={listRef}
      className="relative flex gap-1 overflow-x-auto border-b border-border pb-1"
      role="tablist"
      aria-label={label}
    >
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
            // WKWebView 在鼠标点击后仍匹配 :focus-visible，会画出橙色 outline；
            // 阻止点击聚焦即可，键盘切换仍通过 handleKeyDown 显式 focus()。
            onMouseDown={(e) => e.preventDefault()}
            onKeyDown={(e) => handleKeyDown(e, i)}
            // 选中态只用下划线指示：去掉 focus-ring / 系统默认 outline，
            // 避免键盘或 WKWebView :focus-visible 在标签上画出圆弧描边。
            className={`shrink-0 whitespace-nowrap rounded-sm px-2 py-1 text-2xs font-medium outline-none focus:outline-none focus-visible:outline-none transition-colors ${
              active ? "text-accent" : "text-text-secondary hover:text-text"
            }`}
          >
            {item.label}
          </button>
        );
      })}
      {underline && (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute bottom-0 h-0.5 rounded-full bg-accent transition-[left,width] duration-300 ease-out"
          style={{ left: underline.left, width: underline.width }}
        />
      )}
    </div>
  );
}
