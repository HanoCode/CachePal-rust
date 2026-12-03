/**
 * 三态勾选框，遵循 a11y 约定（§7）：role="checkbox"，
 * 半选态使用 aria-checked="mixed"。用于聚合多个可独立勾选子项的来源行。
 * disabled 为 true 时不可点击（例如该来源下没有任何可选项）。
 */
export function TriStateCheckbox({
  checked,
  onChange,
  label,
  indeterminate = false,
  disabled = false,
}: {
  checked: boolean;
  onChange: () => void;
  label: string;
  indeterminate?: boolean;
  disabled?: boolean;
}) {
  const state = indeterminate ? "mixed" : checked ? "true" : "false";
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={state}
      aria-label={label}
      aria-disabled={disabled}
      disabled={disabled}
      onClick={onChange}
      className={`focus-ring flex h-4 w-4 shrink-0 items-center justify-center rounded-[var(--radius-xs)] border ${
        disabled ? "cursor-not-allowed opacity-40" : ""
      }`}
      style={{
        borderColor: checked || indeterminate ? "var(--accent)" : "var(--border-strong)",
        background: checked || indeterminate ? "var(--accent)" : "transparent",
      }}
    >
      {checked ? (
        <svg width="10" height="10" viewBox="0 0 12 12" aria-hidden="true">
          <path
            d="M2 6.2 4.8 9 10 3.4"
            fill="none"
            stroke="white"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      ) : indeterminate ? (
        <span className="h-0.5 w-2 rounded-full bg-white" />
      ) : null}
    </button>
  );
}
