import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { CornerDownLeft, Search } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { useT } from "@/lib/i18n";

export type CommandItem = {
  id: string;
  /** 展示名，调用方负责翻译。 */
  label: string;
  /** 右侧补充说明，例如所在分组或快捷键。 */
  hint?: string;
  /** 分组标题，按首次出现顺序渲染。 */
  group: string;
  icon?: LucideIcon;
  /** 额外搜索词（拼音、英文别名），只参与匹配不展示。 */
  keywords?: string;
  run: () => void;
};

/**
 * 全局命令面板（⌘K / Ctrl+K）。
 *
 * 定位：键盘用户的第一入口。只负责“找到并执行”，不承载任何业务状态；
 * 所有命令由 App 注入，因此不会出现第二套导航真相源。
 * 无障碍：dialog + combobox + listbox + aria-activedescendant，↑↓ 移动、↵ 执行、Esc 关闭。
 */
export function CommandPalette({
  open,
  onClose,
  items,
}: {
  open: boolean;
  onClose: () => void;
  items: CommandItem[];
}) {
  const t = useT();
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);

  // 每次打开重置查询与选中项，并把焦点交给输入框。
  useEffect(() => {
    if (!open) return;
    setQuery("");
    setActive(0);
    const id = window.setTimeout(() => inputRef.current?.focus(), 0);
    return () => window.clearTimeout(id);
  }, [open]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items;
    return items.filter((item) =>
      `${item.label} ${item.hint ?? ""} ${item.group} ${item.keywords ?? ""}`
        .toLowerCase()
        .includes(q),
    );
  }, [items, query]);

  // 查询变化后回到第一项，避免索引越界。
  useEffect(() => {
    setActive(0);
  }, [query]);

  // 选中项滚动到可视区域（列表可能超过一屏）。
  useEffect(() => {
    if (!open) return;
    listRef.current
      ?.querySelector<HTMLElement>(`[data-cmd-index="${active}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }, [active, open]);

  if (!open) return null;

  const run = (item: CommandItem) => {
    onClose();
    // 先关闭再执行，避免命令触发新视图时面板仍盖在上面。
    window.setTimeout(() => item.run(), 0);
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((i) => (filtered.length === 0 ? 0 : (i + 1) % filtered.length));
      return;
    }
    if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((i) => (filtered.length === 0 ? 0 : (i - 1 + filtered.length) % filtered.length));
      return;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      const item = filtered[active];
      if (item) run(item);
    }
  };

  // 分组标题只在首次出现的位置渲染。
  let lastGroup = "";

  return createPortal(
    <div className="fixed inset-0 z-[60] flex items-start justify-center p-6 pt-[12vh]">
      <div
        className="absolute inset-0 bg-black/25"
        style={{ backdropFilter: "blur(10px)" }}
        onClick={onClose}
        aria-hidden="true"
      />
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t("命令面板")}
        onKeyDown={onKeyDown}
        className="dialog-surface relative w-full max-w-[560px] overflow-hidden rounded-xl border border-border bg-surface"
        style={{ boxShadow: "var(--shadow-pop)" }}
      >
        <div className="flex items-center gap-2 border-b border-border px-4">
          <Search size={15} className="shrink-0 text-text-muted" />
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            role="combobox"
            aria-expanded="true"
            aria-controls="command-list"
            aria-activedescendant={filtered[active] ? `command-${filtered[active].id}` : undefined}
            aria-autocomplete="list"
            placeholder={t("搜索页面、操作或设置…")}
            className="h-12 w-full bg-transparent text-sm outline-none placeholder:text-text-muted"
          />
        </div>

        <div ref={listRef} id="command-list" role="listbox" className="max-h-[46vh] overflow-y-auto p-2">
          {filtered.length === 0 && (
            <div className="px-3 py-8 text-center text-xs text-text-muted">{t("没有匹配的命令")}</div>
          )}
          {filtered.map((item, index) => {
            const Icon = item.icon;
            const showGroup = item.group !== lastGroup;
            lastGroup = item.group;
            const selected = index === active;
            return (
              <div key={item.id}>
                {showGroup && (
                  <div className="px-2 pb-1 pt-2 text-2xs font-medium text-text-muted">{item.group}</div>
                )}
                <button
                  type="button"
                  id={`command-${item.id}`}
                  data-cmd-index={index}
                  role="option"
                  aria-selected={selected}
                  onMouseMove={() => setActive(index)}
                  onClick={() => run(item)}
                  className={`focus-ring interactive flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm ${
                    selected ? "bg-accent-soft text-accent" : "text-text-secondary hover:bg-surface-2"
                  }`}
                >
                  {Icon ? (
                    <Icon size={15} className="shrink-0" />
                  ) : (
                    <span className="h-[15px] w-[15px] shrink-0" aria-hidden="true" />
                  )}
                  <span className="min-w-0 flex-1 truncate">{item.label}</span>
                  {item.hint && (
                    <span className="shrink-0 text-2xs text-text-muted">{item.hint}</span>
                  )}
                </button>
              </div>
            );
          })}
        </div>

        <div className="flex items-center gap-3 border-t border-border px-4 py-2 text-2xs text-text-muted">
          <span>↑↓ {t("选择")}</span>
          <span className="flex items-center gap-1">
            <CornerDownLeft size={11} /> {t("执行")}
          </span>
          <span>esc {t("关闭")}</span>
          <span className="ml-auto font-mono">⌘K</span>
        </div>
      </div>
    </div>,
    document.body,
  );
}

export default CommandPalette;
