/** Determinate progress bar. Used on the dashboard disk meter and cleaning task. */
export function ProgressBar({
  value,
  max,
  tone = "accent",
}: {
  value: number;
  max: number;
  tone?: "accent" | "destructive";
}) {
  const pct = max > 0 ? Math.min(100, (value / max) * 100) : 0;
  const bg = tone === "accent" ? "var(--accent)" : "var(--destructive)";
  return (
    <div
      role="progressbar"
      aria-valuenow={value}
      aria-valuemin={0}
      aria-valuemax={max}
      className="h-1.5 w-full overflow-hidden rounded-full bg-surface-2"
    >
      <div
        className="h-full rounded-full transition-[width] duration-200 ease-out"
        style={{ width: `${pct}%`, background: bg }}
      />
    </div>
  );
}
