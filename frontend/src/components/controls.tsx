/**
 * Form controls used by the Settings view. All share --control-h height and a
 * single focus ring. Switch = accessible toggle; Select = themed custom listbox
 * (replaces the native <select>, whose popup ignores app theme tokens);
 * NumberField = numeric input with unit suffix.
 */
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown, Plus, X } from "lucide-react";

export function Switch({
  checked,
  onChange,
  label,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className="focus-ring interactive relative h-[22px] w-10 shrink-0 rounded-full border-2 border-transparent"
      style={{
        background: checked ? "var(--accent)" : "var(--border-strong)",
        boxShadow: checked ? "0 1px 2px var(--accent-soft)" : "none",
      }}
    >
      <span
        className="absolute left-0.5 top-1/2 h-4 w-4 rounded-full bg-white shadow-sm transition-transform"
        style={{ transform: `translate(${checked ? "16px" : "0"}, -50%)` }}
      />
    </button>
  );
}

/** 主题化下拉框：弹层由应用自身绘制，样式走 token，深色模式下同样生效。
    弹层通过 Portal 挂到 body，避免被设置卡片/模态框的 overflow 裁切。 */
export function Select<T extends string>({
  value,
  onChange,
  options,
  label,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: string }[];
  label: string;
}) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const [position, setPosition] = useState<{ top: number; left: number; width: number } | null>(null);
  const current = options.find((o) => o.value === value);

  // 按触发按钮计算 fixed 坐标；下方空间不足时向上弹，左边缘与按钮对齐，右侧不越出视口。
  const reposition = useCallback(() => {
    const btn = buttonRef.current;
    const list = listRef.current;
    if (!btn || !list) return;
    const r = btn.getBoundingClientRect();
    const gap = 4;
    const margin = 8;
    const h = list.offsetHeight;
    // 弹层最终宽度取按钮宽度与内容自然宽度的较大者；left 必须基于同一宽度计算，
    // 否则弹层右边缘会越出按钮（旧逻辑用自然宽度算 r.right - w，导致整体右偏）。
    const width = Math.max(r.width, list.offsetWidth);
    const top = r.bottom + gap + h + margin <= window.innerHeight
      ? r.bottom + gap
      : Math.max(margin, r.top - gap - h);
    const left = Math.max(margin, Math.min(r.left, window.innerWidth - width - margin));
    setPosition({ top, left, width });
  }, []);

  useLayoutEffect(() => {
    if (!open) {
      setPosition(null);
      return;
    }
    reposition();
    window.addEventListener("resize", reposition);
    window.addEventListener("scroll", reposition, true);
    return () => {
      window.removeEventListener("resize", reposition);
      window.removeEventListener("scroll", reposition, true);
    };
  }, [open, reposition]);

  // 点击外部或按 Esc 关闭弹层；Portal 节点不在 rootRef 内，需单独判定。
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (!rootRef.current?.contains(target) && !listRef.current?.contains(target)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <div className="relative" ref={rootRef}>
      <button
        ref={buttonRef}
        type="button"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className="outline-none interactive flex h-[var(--control-h)] min-w-[9rem] items-center justify-between gap-2 rounded-lg border border-border bg-surface pl-3 pr-2.5 text-sm text-text shadow-sm focus-visible:border-border-strong focus-visible:shadow-[0_0_0_3px_var(--accent-soft)]"
      >
        <span className="truncate">{current?.label ?? value}</span>
        <ChevronDown size={14} className="shrink-0 text-text-muted" />
      </button>
      {open &&
        createPortal(
          <ul
            ref={listRef}
            role="listbox"
            aria-label={label}
            className="dialog-surface fixed z-[60] overflow-hidden rounded-lg border border-border bg-surface p-1"
            style={{
              boxShadow: "var(--shadow-pop)",
              top: position?.top ?? -9999,
              left: position?.left ?? -9999,
              width: position?.width,
            }}
          >
            {options.map((o) => {
              const selected = o.value === value;
              return (
                <li
                  key={o.value}
                  role="option"
                  aria-selected={selected}
                  onClick={() => {
                    onChange(o.value);
                    setOpen(false);
                  }}
                  className={`flex cursor-pointer items-center justify-between gap-4 whitespace-nowrap rounded-md px-2.5 py-1.5 text-sm ${
                    selected ? "bg-accent-soft font-medium text-accent" : "text-text hover:bg-surface-2"
                  }`}
                >
                  {o.label}
                  {selected && <Check size={14} className="shrink-0" />}
                </li>
              );
            })}
          </ul>,
          document.body
        )}
    </div>
  );
}

export function NumberField({
  value,
  onChange,
  unit,
  label,
  min = 0,
  max = 9999,
  step = 1,
}: {
  value: number;
  onChange: (v: number) => void;
  unit?: string;
  label: string;
  min?: number;
  max?: number;
  step?: number;
}) {
  return (
    <div className="flex h-[var(--control-h)] items-center rounded-lg border border-border bg-surface shadow-sm transition-[border-color,box-shadow] duration-150 focus-within:border-border-strong focus-within:shadow-[0_0_0_3px_var(--accent-soft)]">
      <input
        type="number"
        aria-label={label}
        value={value}
        min={min}
        max={max}
        step={step}
        onChange={(e) => {
          const n = Number(e.target.value);
          if (!Number.isNaN(n)) onChange(Math.min(max, Math.max(min, n)));
        }}
        className="outline-none h-full w-16 rounded-lg bg-transparent px-2 text-right text-sm tabular-nums text-text [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
      />
      {unit && <span className="pr-2.5 text-2xs text-text-muted">{unit}</span>}
    </div>
  );
}

/** Text input for strings. */
export function TextField({
  value,
  onChange,
  label,
  type = "text",
  placeholder,
  className = "",
}: {
  value: string;
  onChange: (v: string) => void;
  label: string;
  type?: "text" | "password";
  placeholder?: string;
  className?: string;
}) {
  return (
    <input
      type={type}
      aria-label={label}
      value={value}
      placeholder={placeholder}
      onChange={(e) => onChange(e.target.value)}
      className={`focus-ring interactive h-[var(--control-h)] w-48 rounded-lg border border-border bg-surface px-3 text-sm text-text shadow-sm transition-[border-color,box-shadow] duration-150 placeholder:text-text-muted focus:border-border-strong focus:shadow-[0_0_0_3px_var(--accent-soft)] ${className}`}
    />
  );
}

/** Tag group input: type + Enter/comma or click 添加; each tag is removable. */
export function TagInput({
  value,
  onChange,
  label,
  placeholder,
  className = "w-64",
}: {
  value: string[];
  onChange: (v: string[]) => void;
  label: string;
  placeholder?: string;
  className?: string;
}) {
  const [draft, setDraft] = useState("");

  const addTags = () => {
    const incoming = draft
      .split(/[,，\n]/u)
      .map((s) => s.trim())
      .filter((s) => s !== "" && !value.includes(s));
    if (incoming.length === 0) return;
    onChange([...value, ...incoming]);
    setDraft("");
  };

  return (
    <div className={`${className} rounded-lg border border-border bg-surface p-2 shadow-sm transition-[border-color,box-shadow] duration-150 focus-within:border-border-strong focus-within:shadow-[0_0_0_3px_var(--accent-soft)]`}>
      <div className="flex flex-wrap items-center gap-1.5">
        {value.map((tag) => (
          <span
            key={tag}
            className="inline-flex h-[var(--control-h-sm)] items-center gap-1 rounded-full bg-accent-soft pl-2 pr-1 text-2xs font-medium text-accent"
          >
            <span className="max-w-[9rem] truncate">{tag}</span>
            <button
              type="button"
              aria-label={`移除 ${tag}`}
              onClick={() => onChange(value.filter((v) => v !== tag))}
              className="focus-ring interactive inline-flex h-4 w-4 items-center justify-center rounded-full hover:bg-destructive-soft hover:text-destructive"
            >
              <X size={10} />
            </button>
          </span>
        ))}
        <input
          type="text"
          aria-label={label}
          value={draft}
          placeholder={value.length === 0 ? placeholder : undefined}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === "," || e.key === "，") {
              e.preventDefault();
              addTags();
            }
          }}
          onBlur={addTags}
          className="outline-none h-[var(--control-h-sm)] min-w-[5rem] flex-1 bg-transparent text-xs text-text placeholder:text-text-muted"
        />
      </div>
      <div className="mt-2 flex justify-end">
        <button
          type="button"
          onMouseDown={(e) => e.preventDefault()}
          onClick={addTags}
          className="focus-ring interactive inline-flex h-[var(--control-h-sm)] items-center gap-1 rounded-md border border-border px-2 text-2xs text-text-secondary hover:border-accent hover:text-accent"
        >
          <Plus size={12} />
          添加
        </button>
      </div>
    </div>
  );
}

/** Segmented control for 2–3 mutually exclusive options. */
export function Segmented<T extends string>({
  value,
  onChange,
  options,
  label,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: string }[];
  label: string;
}) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className="inline-flex h-[var(--control-h)] rounded-lg border border-border bg-surface-2 p-0.5"
    >
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          aria-checked={value === o.value}
          onClick={() => onChange(o.value)}
          className={`focus-ring interactive rounded-md px-2.5 text-2xs font-medium ${
            value === o.value ? "bg-surface text-text shadow-sm" : "text-text-secondary hover:text-text"
          }`}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}
