import { useMemo, useState } from "react";
import { Target } from "lucide-react";
import type { CacheItem } from "@/services/types";
import { t } from "@/lib/i18n";

/**
 * A8: pick enough candidates to free roughly N GB. Selection order follows
 * the risk ladder (safe → confirm → sensitive), largest first. This is a
 * convenience shortcut only: it never bypasses any safety gate, and the user
 * can still change the resulting selection by hand.
 */
interface Props {
  items: CacheItem[];
  onPick: (ids: string[]) => void;
}

const RISK_RANK: Record<string, number> = {
  safe: 0,
  confirm: 1,
  regret: 2,
  sensitive: 3,
};

export function TargetSpacePicker({ items, onPick }: Props) {
  const [gb, setGb] = useState(0);
  const targetBytes = gb > 0 ? gb * 1024 * 1024 * 1024 : 0;

  const eligible = useMemo(
    () =>
      items
        .filter((i) => i.selectable !== false && i.bytes > 0)
        .sort((a, b) => {
          const ra = RISK_RANK[a.risk ?? ""] ?? 9;
          const rb = RISK_RANK[b.risk ?? ""] ?? 9;
          return ra - rb || b.bytes - a.bytes;
        }),
    [items],
  );

  const pick = () => {
    if (targetBytes <= 0) return;
    const ids: string[] = [];
    let sum = 0;
    for (const i of eligible) {
      if (sum >= targetBytes) break;
      ids.push(i.id);
      sum += i.bytes;
    }
    onPick(ids);
  };

  return (
    <div className="mb-4 flex items-center gap-2 rounded-lg border border-border bg-surface-1 px-3 py-2">
      <Target size={14} className="text-text-muted" />
      <span className="text-2xs text-text-secondary">{t("目标空间")}</span>
      <input
        type="number"
        min={0}
        value={gb}
        onChange={(e) => setGb(Math.max(0, Number(e.target.value) || 0))}
        className="focus-ring h-[var(--control-h)] w-16 rounded-lg border border-border bg-surface-2 px-1.5 text-2xs text-text"
        aria-label={t("腾出空间 GB")}
      />
      <span className="text-2xs text-text-muted">GB</span>
      <button
        type="button"
        onClick={pick}
        disabled={targetBytes <= 0}
        className="focus-ring interactive h-[var(--control-h)] rounded-lg bg-accent-soft px-2.5 text-2xs font-medium text-accent disabled:opacity-40"
      >
        {t("按目标勾选")}
      </button>
      <span className="ml-auto text-2xs text-text-muted">{t("按风险从低到高、大小降序，结果可手动调整")}</span>
    </div>
  );
}
