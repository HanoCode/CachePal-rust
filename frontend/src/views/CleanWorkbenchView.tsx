import { useCallback, useEffect, useMemo, useState } from "react";
import { ArrowRight, Loader2, RefreshCw, Sparkles, Trash2, Undo2 } from "lucide-react";
import { CleanWorkbenchService } from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import { Button } from "@/components/Button";
import { Drawer } from "@/components/Drawer";
import { SizeText } from "@/components/SizeText";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { AIExplainPanel, type ExplainSubject } from "@/components/AIExplainPanel";
import { ToolPageShell, toolRowClass } from "@/components/ToolPageShell";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";

interface Entry {
  key: string;
  group: string;
  name: string;
  detail: string;
  sizeBytes: number;
  selectable: boolean;
  default: boolean;
  target: string;
}

interface Group {
  id: string;
  name: string;
  total: number;
  count: number;
  target?: string;
}

interface Aggregate {
  groups: Group[];
  entries: Entry[];
  scannedAt: string;
}

interface CleanResult {
  taskId: string;
  deletedCount: number;
  reclaimed: number;
  undoTasks: string[];
  items: { key: string; name: string; status: string; note?: string }[];
}

/** 统一工作台：一次扫描聚合全部可清理来源，一个清单勾选、一次确认、统一撤销。 */
export function CleanWorkbenchView({ onNavigate }: { onNavigate: (view: string) => void }) {
  const t = useT();
  const [data, setData] = useState<Aggregate | null>(null);
  const [loading, setLoading] = useState(false);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [confirm, setConfirm] = useState(false);
  const [cleaning, setCleaning] = useState(false);
  const [result, setResult] = useState<CleanResult | null>(null);
  const [undone, setUndone] = useState(false);
  const [error, setError] = useState("");
  const [filter, setFilter] = useState("all");
  const [explain, setExplain] = useState<ExplainSubject | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const dto = (await CleanWorkbenchService.Aggregate()) as unknown as Aggregate;
      setData(dto);
      const defaults = new Set((dto.entries ?? []).filter((e) => e.default).map((e) => e.key));
      setChecked(defaults);
      setResult(null);
      setUndone(false);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const entries = useMemo(
    () => (data?.entries ?? []).filter((e) => filter === "all" || e.group === filter),
    [data, filter],
  );
  const checkedBytes = useMemo(
    () => (data?.entries ?? []).filter((e) => checked.has(e.key)).reduce((n, e) => n + e.sizeBytes, 0),
    [data, checked],
  );
  const activeGroup = useMemo(
    () => (data?.groups ?? []).find((g) => g.id === filter),
    [data, filter],
  );

  const runClean = useCallback(async () => {
    setCleaning(true);
    try {
      const out = (await CleanWorkbenchService.Clean([...checked], false)) as unknown as CleanResult;
      setResult(out);
      setUndone(false);
      setConfirm(false);
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setCleaning(false);
    }
  }, [checked, load]);

  const runUndo = useCallback(async () => {
    if (!result?.undoTasks?.length) return;
    const ok = await CleanWorkbenchService.Undo(result.undoTasks);
    setUndone(ok);
    if (ok) await load();
  }, [result, load]);

  return (
    <>
      <ToolPageShell
        title={t("统一工作台")}
        subtitle={t("一次扫描聚合可再生缓存与安装包；一个清单勾选、一次确认、统一撤销。")}
        actions={<Button variant="secondary" icon={RefreshCw} spinning={loading} onClick={() => void load()}>{t("重新扫描")}</Button>}
        toolbar={
          <>
            {(data?.groups ?? []).map((g) => (
              <button key={g.id} type="button" className={`rounded-lg px-3 py-2 text-xs ${filter === g.id ? "bg-accent-soft font-medium text-accent" : "text-text-secondary hover:bg-surface-2"}`} onClick={() => setFilter(g.id)}>
                {t(g.name)}<span className="ml-1.5 tabular text-2xs opacity-70">{g.count || "—"}</span>
              </button>
            ))}
            <span className="ml-auto flex items-center gap-2">
              <span className="text-xs text-text-secondary">{t("已选 {n} 项", { n: checked.size })}</span>
              <SizeText bytes={checkedBytes} />
              <Button variant="primary" size="sm" icon={Trash2} disabled={checked.size === 0} onClick={() => setConfirm(true)}>{t("统一清理")}</Button>
            </span>
          </>
        }
        footer={
          <>
            <span className="text-xs text-text-muted">
              {result
                ? undone
                  ? t("已撤销，文件已从回收站还原")
                  : t("已清理 {n} 项 · {s}", { n: result.deletedCount, s: formatBytes(result.reclaimed) })
                : t("大文件、重复文件、卸载残留与启动项请从对应入口处理；本页只做可统一撤销的清理。")}
            </span>
            {result?.undoTasks?.length ? <Button variant="secondary" icon={Undo2} disabled={undone} onClick={() => void runUndo()}>{t("撤销本次清理")}</Button> : null}
          </>
        }
      >
        {error && <div className="px-5 py-3 text-sm text-destructive">{error}</div>}
        {loading && entries.length === 0 ? (
          <div className="flex items-center gap-2 px-5 py-16 text-sm text-text-muted"><Loader2 size={16} className="animate-spin" />{t("正在聚合扫描…")}</div>
        ) : entries.length === 0 ? (
          activeGroup?.target ? (
            <div className="flex flex-col items-center gap-3 px-5 py-16 text-center">
              <div className="text-sm text-text-muted">{t("{name} 需在专门页面扫描后处理，避免拖慢本页聚合。", { name: activeGroup.name })}</div>
              <Button variant="secondary" icon={ArrowRight} onClick={() => onNavigate(activeGroup.target!)}>{t("前往{name}", { name: activeGroup.name })}</Button>
            </div>
          ) : (
            <div className="px-5 py-16 text-center text-sm text-text-muted">{t(filter === "all" ? "暂无可清理项" : "该分组暂无可清理项")}</div>
          )
        ) : (
          <>
            {entries.length > 0 && (
              <AIAnalysisCard
                mode="items"
                domain="cleanup"
                items={entries.map((e) => ({
                  id: e.key,
                  name: e.name,
                  category: e.group,
                  sizeBytes: e.sizeBytes,
                  risk: e.selectable ? "confirm" : "protected",
                  selectable: e.selectable,
                  note: e.detail,
                }))}
                compact
                onAdvice={(advice) => {
                  if (advice.action === "show_details" || advice.action === "navigate_to") {
                    // 定位到建议的分组：切换对应的过滤 tab 使条目可见。
                    if (advice.target) setFilter(advice.target);
                  } else if (advice.action === "run_scan") {
                    void load();
                  }
                }}
              />
            )}
            {entries.map((e) => (
            <div key={e.key} className={toolRowClass}>
              <input
                type="checkbox"
                className="mt-1 size-4 shrink-0"
                checked={checked.has(e.key)}
                onChange={(ev) => setChecked((prev) => {
                  const next = new Set(prev);
                  if (ev.target.checked) next.add(e.key);
                  else next.delete(e.key);
                  return next;
                })}
              />
              <div className="min-w-0 flex-1">
                <div className="truncate text-sm font-medium">{e.name}</div>
                <div className="truncate text-xs text-text-muted">{e.detail}</div>
              </div>
              <SizeText bytes={e.sizeBytes} />
              <button
                type="button"
                aria-label={t("AI 解读")}
                title={t("AI 解读")}
                onClick={() => setExplain({
                  title: e.name,
                  facts: {
                    name: e.name,
                    category: e.group,
                    sizeBytes: e.sizeBytes,
                    note: e.detail,
                    selectable: e.selectable,
                  },
                })}
                className="focus-ring interactive shrink-0 rounded p-1 text-text-muted hover:text-accent"
              >
                <Sparkles size={15} />
              </button>
              {e.group === "installer" && (
                <button type="button" className="flex items-center gap-1 text-xs text-accent hover:underline" onClick={() => onNavigate("installer")}>
                  {t("详情")}<ArrowRight size={12} />
                </button>
              )}
            </div>
          ))}
            </>
        )}
      </ToolPageShell>

      <Drawer open={confirm} onClose={() => setConfirm(false)} title={t("确认统一清理")}>
        <div className="space-y-4 px-5 py-4">
          <p className="text-sm text-text-secondary">{t("选中的 {n} 项将经系统回收站删除，可在完成后统一撤销。", { n: checked.size })}</p>
          <div className="rounded-lg bg-surface-2 px-3 py-2"><SizeText bytes={checkedBytes} /></div>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setConfirm(false)}>{t("取消")}</Button>
            <Button variant="danger" icon={cleaning ? Loader2 : Trash2} spinning={cleaning} disabled={cleaning} onClick={() => void runClean()}>{t("确认清理")}</Button>
          </div>
        </div>
      </Drawer>

      {result && result.items.length > 0 && (
        <Drawer open onClose={() => setResult(null)} title={t("清理结果")}>
          <div className="space-y-2 px-5 py-4">
            {result.items.map((it, i) => (
              <div key={`${it.key}:${i}`} className="flex items-center justify-between gap-3 rounded-lg bg-surface-2 px-3 py-2 text-sm">
                <span className="min-w-0 truncate">{it.name}</span>
                <span className={it.status === "deleted" ? "text-regenerable" : "text-text-muted"}>{t(it.status)}</span>
              </div>
            ))}
          </div>
        </Drawer>
      )}
      {explain && <AIExplainPanel subject={explain} onClose={() => setExplain(null)} />}
    </>
  );
}
