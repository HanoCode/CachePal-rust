import { formatBytes, formatBytesExact } from "@/lib/format";
import { Hint } from "@/components/Hint";

/**
 * Human-readable size, right-aligned tabular numerals, exact bytes on hover (§1).
 */
export function SizeText({
  bytes,
  className = "",
}: {
  bytes: number;
  className?: string;
}) {
  return (
    <Hint content={formatBytesExact(bytes)}><span
      className={`tabular text-text tabular-nums ${className}`}
    >
      {formatBytes(bytes)}
    </span></Hint>
  );
}
