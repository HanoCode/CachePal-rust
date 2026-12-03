import { useMemo } from "react";
import { PieChart } from "lucide-react";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";
import type { ScanSummary } from "@/services/types";
import { Hint } from "@/components/Hint";

/**
 * 空间归因卡片：把「磁盘用了多少」和「CachePal 解释了多少」对上账。
 *
 * 全部从现有 ScanSummary 计算，不新增后端调用：
 *   used        = disk.totalBytes - disk.freeBytes
 *   attributed  = 所有已扫描条目的字节和（含不可清理项）
 *   reclaimable = summary.reclaimableBytes
 *   unattributed= used - attributed，下限 0
 *
 * 未归因大是正常的：系统、应用本体、媒体和文档本来就不在缓存规则覆盖内。
 * 把它摆出来，用户才不会在清完 20G 之后误以为工具没用。
 */
export function AttributionCard({ summary }: { summary: ScanSummary }) {
  const t = useT();
  const data = useMemo(() => {
    const used = Math.max(0, summary.disk.totalBytes - summary.disk.freeBytes);
    let attributed = 0;
    for (const src of summary.sources ?? []) {
      for (const item of src.items ?? []) attributed += item.bytes ?? 0;
    }
    const reclaimable = Math.min(summary.reclaimableBytes, attributed);
    const other = Math.max(0, attributed - reclaimable);
    const unattributed = Math.max(0, used - attributed);
    const coverage = used > 0 ? Math.min(1, attributed / used) : 0;
    return { used, attributed, reclaimable, other, unattributed, coverage };
  }, [summary]);

  const pct = (v: number) => (data.used > 0 ? (v / data.used) * 100 : 0);
  const segments = [
    { key: "reclaimable", label: t("可清理"), bytes: data.reclaimable, cls: "bg-accent" },
    { key: "other", label: t("已归因其他"), bytes: data.other, cls: "bg-redownload" },
    { key: "unattributed", label: t("未归因"), bytes: data.unattributed, cls: "bg-surface-2" },
  ];

  return (
    <div className="card p-4">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 text-xs font-medium text-text-secondary">
          <PieChart size={13} />
          {t("空间归因")}
        </div>
        <span className="tabular text-2xs text-text-muted">
          {t("{pct}% 已解释", { pct: Math.round(data.coverage * 100) })}
        </span>
      </div>

      <div className="mt-3 flex h-2 w-full overflow-hidden rounded-full bg-surface-2" role="img"
        aria-label={t("磁盘空间归因")}>
        {segments.map((s) => (
          <Hint content={`${s.label} ${formatBytes(s.bytes)}`}><div key={s.key} className={s.cls} style={{ width: `${pct(s.bytes)}%` }} /></Hint>
        ))}
      </div>

      <div className="mt-3 flex flex-wrap gap-x-4 gap-y-1">
        {segments.map((s) => (
          <div key={s.key} className="flex items-center gap-1.5 text-2xs text-text-secondary">
            <span className={`h-2 w-2 shrink-0 rounded-sm ${s.cls}`} />
            <span>{s.label}</span>
            <span className="tabular text-text">{formatBytes(s.bytes)}</span>
          </div>
        ))}
      </div>

      {data.unattributed > 0 && (
        <p className="mt-2 text-2xs leading-relaxed text-text-muted">
          {t("未归因部分是系统、应用、媒体与文档，不属于缓存；清理不会改变这部分占用。")}
        </p>
      )}
    </div>
  );
}
