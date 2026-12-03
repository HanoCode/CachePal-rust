import { t } from "@/lib/i18n";
import { formatBytes } from "@/lib/format";
import { useSettingsStore } from "@/stores/settingsStore";
import type { CacheItem } from "@/services/types";
import { Hint } from "@/components/Hint";

interface Bucket {
  key: number;
  label: string;
  bytes: number;
  count: number;
}

/**
 * 时间桶柱状图：按候选项最新修改时间分桶。桶边界来自设置，
 * 点击任一柱筛选该时间段；再次点击或「全部时间」清除筛选。
 * 未知时间（-1/null）不进入图表，但仍由列表正常展示。
 */
export function TimeBucketChart({
  items,
  active,
  onChange,
}: {
  items: CacheItem[];
  active: number | null;
  onChange: (bucket: number | null) => void;
}) {
  const bounds = useSettingsStore((s) => s.settings.timeBuckets);
  const edges = bounds.length > 1 ? bounds : [0, 1, 3, 7, 14, 30, 90, 180, 365];

  const buckets: Bucket[] = edges.map((from, i) => ({
    key: from,
    label: i === edges.length - 1 ? `${from}d+` : `${from}-${edges[i + 1]}d`,
    bytes: 0,
    count: 0,
  }));

  for (const it of items) {
    const days = it.lastUsedDaysAgo;
    if (days === null || days === undefined || days < 0) continue;
    let idx = edges.length - 1;
    for (let i = 0; i < edges.length - 1; i++) {
      if (days >= edges[i] && days < edges[i + 1]) {
        idx = i;
        break;
      }
    }
    buckets[idx].bytes += it.bytes;
    buckets[idx].count++;
  }

  const max = Math.max(1, ...buckets.map((b) => b.bytes));

  return (
    <div className="card mb-5 p-3">
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-text-secondary">{t("时间分布")}</span>
        <button
          type="button"
          className="focus-ring interactive text-2xs text-text-muted hover:text-text"
          onClick={() => onChange(null)}
        >
          {active === null ? t("全部时间") : t("清除筛选")}
        </button>
      </div>
      <div className="flex h-16 items-end gap-1">
        {buckets.map((b) => (
          <Hint content={`${b.label} · ${formatBytes(b.bytes)} · ${b.count}`}><button
            key={b.key}
            type="button"
            onClick={() => onChange(active === b.key ? null : b.key)}
            className="focus-ring interactive flex h-full flex-1 flex-col items-center justify-end gap-1"
          >
            <span className="text-2xs text-text-muted">{b.count > 0 ? formatBytes(b.bytes) : ""}</span>
            <span
              className={`w-full rounded-t ${active === b.key ? "bg-accent" : "bg-accent-soft"}`}
              style={{ height: `${Math.max(b.bytes > 0 ? 6 : 0, (b.bytes / max) * 100)}%`, minHeight: 2 }}
            />
            <span className="text-2xs text-text-muted">{b.label}</span>
          </button></Hint>
        ))}
      </div>
    </div>
  );
}
