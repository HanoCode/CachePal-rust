import { useEffect, useMemo, useState } from "react";
import { TrendingUp } from "lucide-react";
import { fetchScanTrend } from "@/services/api";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";
import { Hint } from "@/components/Hint";

interface Snapshot {
  at: string;
  sources: { id: string; category: string; bytes: number; items: number }[];
  dirs?: { path: string; bytes: number }[];
}

interface GrowthRow {
  id: string;
  category: string;
  deltaBytes: number;
  windowDays: number;
  stale: boolean;
  label: string;
}

interface DirGrowthRow {
  path: string;
  deltaBytes: number;
  windowDays: number;
  stale: boolean;
}

interface TrendPayload {
  enabled: boolean;
  snapshots: Snapshot[];
  growth7: GrowthRow[];
  growth30: GrowthRow[];
  dirGrowth7?: DirGrowthRow[];
  dirGrowth30?: DirGrowthRow[];
  apfs: { supported: boolean; count: number; hint: string };
}

/** 目录路径拆成 basename + 父路径，展示时突出目录名。 */
function splitPath(path: string): { name: string; parent: string } {
  const normalized = path.replace(/\/+$/, "");
  const idx = Math.max(normalized.lastIndexOf("/"), normalized.lastIndexOf("\\"));
  if (idx <= 0) return { name: normalized, parent: "" };
  return { name: normalized.slice(idx + 1), parent: normalized.slice(0, idx) };
}

/** 单个来源的历史大小迷你折线（只读）。不足 2 点时留空。 */
function Sparkline({ points, positive }: { points: number[]; positive: boolean }) {
  const W = 56;
  const H = 18;
  if (points.length < 2) return null;
  const max = Math.max(...points, 1);
  const min = Math.min(...points, 0);
  const span = max - min || 1;
  const coords = points
    .map((v, i) => `${(i / (points.length - 1)) * W},${H - ((v - min) / span) * (H - 2) - 1}`)
    .join(" ");
  // 增长=红、收缩=绿，与增长榜数字颜色一致（涨红跌绿）。
  const stroke = positive ? "var(--destructive)" : "var(--regenerable)";
  return (
    <svg width={W} height={H} viewBox={`0 0 ${W} ${H}`} className="shrink-0" aria-hidden="true">
      <polyline points={coords} fill="none" stroke={stroke} strokeWidth={1.25} strokeLinejoin="round" strokeLinecap="round" />
    </svg>
  );
}

/** 扫描趋势卡：只在设置开启时展示 7/30 天增长榜；全只读，不提供删除入口。 */
export function TrendCard() {
  const t = useT();
  const [trend, setTrend] = useState<TrendPayload | null>(null);
  const [window, setWindow] = useState<7 | 30>(7);
  const [view, setView] = useState<"source" | "dir">("source");

  useEffect(() => {
    let alive = true;
    void fetchScanTrend()
      .then((d) => {
        if (alive) setTrend(d as unknown as TrendPayload);
      })
      .catch(() => {
        /* 趋势读取失败不影响概览 */
      });
    return () => {
      alive = false;
    };
  }, []);

  // 按来源 id / 目录路径预计算历史大小序列，供每行 sparkline 使用。
  const seriesById = useMemo(() => {
    const map = new Map<string, number[]>();
    for (const snap of trend?.snapshots ?? []) {
      for (const s of snap.sources) {
        const arr = map.get(s.id) ?? [];
        arr.push(s.bytes);
        map.set(s.id, arr);
      }
    }
    return map;
  }, [trend]);
  const seriesByPath = useMemo(() => {
    const map = new Map<string, number[]>();
    for (const snap of trend?.snapshots ?? []) {
      for (const d of snap.dirs ?? []) {
        const arr = map.get(d.path) ?? [];
        arr.push(d.bytes);
        map.set(d.path, arr);
      }
    }
    return map;
  }, [trend]);

  if (!trend || !trend.enabled) return null;
  const sourceRows = (window === 7 ? trend.growth7 : trend.growth30).slice(0, 6);
  const dirRows = (window === 7 ? trend.dirGrowth7 ?? [] : trend.dirGrowth30 ?? []).slice(0, 6);

  return (
    <div className="card p-4">
      <div className="flex items-center gap-2">
        <TrendingUp size={15} className="text-accent" />
        <span className="text-sm font-medium">{t("增长榜")}</span>
        <div className="ml-auto flex gap-1">
          {(["source", "dir"] as const).map((v) => (
            <button
              key={v}
              type="button"
              onClick={() => setView(v)}
              className={`focus-ring rounded px-2 py-0.5 text-2xs ${
                view === v ? "bg-accent-soft text-accent" : "text-text-muted"
              }`}
            >
              {t(v === "source" ? "按来源" : "按目录")}
            </button>
          ))}
          <span className="mx-0.5 w-px bg-border" />
          {([7, 30] as const).map((d) => (
            <button
              key={d}
              type="button"
              onClick={() => setWindow(d)}
              className={`focus-ring rounded px-2 py-0.5 text-2xs ${
                window === d ? "bg-accent-soft text-accent" : "text-text-muted"
              }`}
            >
              {t("{n} 天", { n: d })}
            </button>
          ))}
        </div>
      </div>
      {(view === "source" ? sourceRows : dirRows).length === 0 ? (
        <p className="mt-2 text-xs text-text-muted">
          {t(view === "dir" ? "目录级记录尚未积累：完成一次扫描后，再次扫描即可看到增长" : "尚无足够扫描记录")}
        </p>
      ) : (
        <ul className="mt-3 space-y-1.5">
          {view === "source"
            ? sourceRows.map((r) => (
                <li key={r.id} className="flex items-center gap-2 text-xs">
                  <Hint content={r.label}><span className="min-w-0 flex-1 truncate text-text-secondary">
                    {r.label}
                    {r.stale && <span className="ml-1 text-text-muted">({t("失效规则")})</span>}
                  </span></Hint>
                  <Sparkline points={seriesById.get(r.id) ?? []} positive={r.deltaBytes > 0} />
                  <span className={r.deltaBytes > 0 ? "text-destructive" : "text-regenerable"}>
                    {r.deltaBytes > 0 ? "+" : ""}
                    {formatBytes(Math.abs(r.deltaBytes))}
                  </span>
                </li>
              ))
            : dirRows.map((r) => {
                const { name, parent } = splitPath(r.path);
                return (
                  <li key={r.path} className="flex items-center gap-2 text-xs">
                    <Hint content={r.path}><span className="min-w-0 flex-1 truncate text-text-secondary">
                      {name}
                      {parent && <span className="ml-1 text-2xs text-text-muted">{parent}</span>}
                      {r.stale && <span className="ml-1 text-text-muted">({t("目录已消失")})</span>}
                    </span></Hint>
                    <Sparkline points={seriesByPath.get(r.path) ?? []} positive={r.deltaBytes > 0} />
                    <span className={r.deltaBytes > 0 ? "text-destructive" : "text-regenerable"}>
                      {r.deltaBytes > 0 ? "+" : ""}
                      {formatBytes(Math.abs(r.deltaBytes))}
                    </span>
                  </li>
                );
              })}
        </ul>
      )}
      {trend.apfs.supported && trend.apfs.count > 0 && (
        <p className="mt-3 border-t border-border pt-2 text-2xs text-text-muted">
          {t(trend.apfs.hint || "存在 APFS 本地快照，实际可回收空间可能小于显示值")}
        </p>
      )}
    </div>
  );
}
