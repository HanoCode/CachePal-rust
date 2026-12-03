import { useCallback, useRef, useState, type ReactNode, type KeyboardEvent } from "react";
import { defaultRangeExtractor, useVirtualizer } from "@tanstack/react-virtual";

/** 大列表按可见范围挂载；小列表保留自然高度，焦点所在行不会被滚动卸载。 */
export function VirtualList<T>({ items, itemKey, renderItem, label, estimateSize = 40, maxHeight = 480, gap = 0 }: {
  items: readonly T[];
  itemKey: (item: T) => string;
  renderItem: (item: T, index: number) => ReactNode;
  label: string;
  estimateSize?: number;
  maxHeight?: number;
  gap?: number;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [focused, setFocused] = useState<string | null>(null);
  const enabled = items.length > 50;
  const focusedIndex = focused === null ? -1 : items.findIndex((item) => itemKey(item) === focused);
  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => ref.current,
    estimateSize: () => estimateSize,
    getItemKey: (index) => itemKey(items[index]),
    overscan: 6,
    enabled,
    rangeExtractor: useCallback((range) => {
      const indexes = defaultRangeExtractor(range);
      if (focusedIndex >= 0 && !indexes.includes(focusedIndex)) indexes.push(focusedIndex);
      return indexes.sort((a, b) => a - b);
    }, [focusedIndex]),
  });

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "Tab") return;
    const row = (event.target as HTMLElement).closest<HTMLElement>("[data-virtual-row]");
    if (!row || row.parentElement?.parentElement !== ref.current) return;
    const controls = Array.from(row.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled), a[href], [tabindex="0"]'));
    const edge = event.shiftKey ? controls[0] : controls[controls.length - 1];
    if (event.target !== edge && !(controls.length === 0 && event.target === row)) return;
    const next = Number(row.dataset.index) + (event.shiftKey ? -1 : 1);
    if (next < 0 || next >= items.length) return;
    const backwards = event.shiftKey;
    event.preventDefault();
    virtualizer.scrollToIndex(next, { align: "auto" });
    requestAnimationFrame(() => requestAnimationFrame(() => {
      const nextRow = ref.current?.querySelector<HTMLElement>(`:scope > div > [data-virtual-row][data-index="${next}"]`);
      const targets = nextRow?.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled), a[href], [tabindex="0"]');
      const target = backwards ? targets?.[targets.length - 1] : targets?.[0];
      (target ?? nextRow)?.focus({ preventScroll: true });
    }));
  };

  if (!enabled) return <>{items.map((item, index) => <div key={itemKey(item)}>{renderItem(item, index)}</div>)}</>;
  return (
    <div ref={ref} role="list" aria-label={label} tabIndex={0} className="focus-ring overflow-auto" style={{ height: Math.min(maxHeight, items.length * estimateSize), overflowAnchor: "none" }} onKeyDownCapture={onKeyDown}
      onFocusCapture={(event) => {
        let row = (event.target as HTMLElement).closest<HTMLElement>("[data-virtual-row]");
        while (row && row.parentElement?.parentElement !== ref.current) row = row.parentElement?.closest<HTMLElement>("[data-virtual-row]") ?? null;
        if (row?.dataset.rowKey) setFocused(row.dataset.rowKey);
      }}
      onBlurCapture={(event) => { if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setFocused(null); }}>
      <div style={{ height: virtualizer.getTotalSize(), position: "relative", width: "100%" }}>
        {virtualizer.getVirtualItems().map((row) => (
          <div key={row.key} ref={virtualizer.measureElement} data-index={row.index} data-virtual-row tabIndex={-1} className="focus-ring" data-row-key={itemKey(items[row.index])} role="listitem" aria-posinset={row.index + 1} aria-setsize={items.length}
            style={{ position: "absolute", top: 0, left: 0, width: "100%", paddingBottom: gap, transform: `translateY(${row.start}px)` }}>
            {renderItem(items[row.index], row.index)}
          </div>
        ))}
      </div>
    </div>
  );
}
