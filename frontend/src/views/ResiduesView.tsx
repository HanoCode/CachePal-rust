import { useCallback, useEffect, useMemo, useState } from "react";
import { CheckCircle2, EyeOff, Loader2, RefreshCw, ShieldAlert, Trash2, Undo2 } from "lucide-react";
import { Button } from "@/components/Button";
import { Drawer } from "@/components/Drawer";
import { EmptyState } from "@/components/EmptyState";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { ToolPageShell, toolRowBase, toolTabClass } from "@/components/ToolPageShell";
import { ScanState } from "@/components/ScanState";
import { TriStateCheckbox } from "@/components/TriStateCheckbox";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import {
  cleanResidues,
  fetchResidues,
  ignoreOrphan,
  residueReinstallGuard,
  undoUninstall,
  type AppResidue,
  type UninstallResult,
} from "@/services/api";
import { Hint } from "@/components/Hint";

type Risk = AppResidue["risk"];

/** 按所在目录（Caches / Application Support…）分组展示，同目录的残留归为一组。 */
function dirOf(path: string): string {
  const homeMarker = "/Library/";
  const i = path.indexOf(homeMarker);
  if (i < 0) return path;
  const rest = path.slice(i + homeMarker.length);
  return `~/Library/${rest.split("/")[0] ?? rest}`;
}

/**
 * 卸载残留页：列出已卸载应用遗留的数据目录（设置开启 appResidueEnabled 后）。
 * risk=audit（Group Containers / LaunchAgents / LaunchDaemons）仅审计不可清理；
 * 可清理项进回收站、可撤销；执行前后端双重校验（发现结果白名单 + 重装保护）。
 */
export function ResiduesView() {
  const settings = useSettingsStore((s) => s.settings);
  const tt = useT();
  const showToast = useToastStore((s) => s.show);

  const enabled = settings.appResidueEnabled === true;
  const [items, setItems] = useState<AppResidue[]>([]);
  const [loading, setLoading] = useState(false);
  const [filter, setFilter] = useState<"all" | Risk>("all");
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [running, setRunning] = useState(false);
  const [lastResult, setLastResult] = useState<UninstallResult | null>(null);
  const [undoing, setUndoing] = useState(false);
  const [justCleaned, setJustCleaned] = useState(false);
  const [ignoring, setIgnoring] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const list = await fetchResidues();
      setItems(list);
      setSelected(new Set());
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setLoading(false);
    }
  }, [showToast]);

  useEffect(() => {
    if (enabled) void load();
  }, [enabled, load]);

  /** 忽略整个 bundle：加入「始终忽略」名单后，后续清单不再出现。 */
  const ignoreBundle = useCallback(
    async (bundleId: string) => {
      if (!bundleId) return;
      setIgnoring(bundleId);
      try {
        const ok = await ignoreOrphan(bundleId);
        showToast(ok ? tt("已忽略，后续清单不再显示该应用") : tt("忽略失败"), ok ? "success" : "error");
        if (ok) void load();
      } catch (e) {
        showToast(e instanceof Error ? e.message : String(e), "error");
      } finally {
        setIgnoring(null);
      }
    },
    [load, showToast, tt],
  );

  const runClean = useCallback(async () => {
    if (selected.size === 0) return;
    setRunning(true);
    try {
      // 执行前前端先跑一次重装保护（后端 CleanResidues 还会再校验一次）。
      if (await residueReinstallGuard([...selected])) {
        showToast(tt("检测到应用已被重新安装，已中止清理以保护数据"), "error");
        setConfirmOpen(false);
        void load();
        return;
      }
      const result = await cleanResidues([...selected]);
      setLastResult(result);
      setConfirmOpen(false);
      if (result.deletedCount > 0) {
        setJustCleaned(true);
        setTimeout(() => setJustCleaned(false), 1300);
        showToast(tt("已清理 {n} 项，可从回收站还原", { n: result.deletedCount }));
        void load();
      } else if (result.failedCount > 0) {
        showToast(tt("清理失败，见逐项原因"), "error");
      } else {
        showToast(tt("没有项被移除"), "info");
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setRunning(false);
    }
  }, [selected, load, showToast, tt]);

  const runUndo = useCallback(async () => {
    if (!lastResult?.taskId) return;
    setUndoing(true);
    try {
      const ok = await undoUninstall(lastResult.taskId);
      showToast(ok ? tt("已从回收站还原") : tt("还原失败：回收站可能已被清空"), ok ? "success" : "error");
      if (ok) void load();
    } finally {
      setUndoing(false);
    }
  }, [lastResult, load, showToast, tt]);

  /** 按目录分组（保持 risk 排序）；audit 项不可勾选。 */
  const groups = useMemo(() => {
    const filtered = items.filter((r) => filter === "all" || r.risk === filter);
    const map = new Map<string, AppResidue[]>();
    for (const r of filtered) {
      const key = r.bundle || r.bundleId || dirOf(r.path);
      const list = map.get(key) ?? [];
      list.push(r);
      map.set(key, list);
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  }, [items, filter]);

  /** 当前筛选下可勾选的项（audit 仅审计，不参与全选）。 */
  const selectableVisible = useMemo(
    () => groups.flatMap(([, rows]) => rows.filter((r) => r.risk !== "audit")),
    [groups],
  );
  const allVisibleSelected = selectableVisible.length > 0 && selectableVisible.every((r) => selected.has(r.path));

  const toggleAll = () => {
    setSelected((prev) => {
      const next = new Set(prev);
      for (const r of selectableVisible) {
        if (allVisibleSelected) next.delete(r.path);
        else next.add(r.path);
      }
      return next;
    });
  };

  /** 程序名勾选框：全选/取消该程序下全部可清理残留。 */
  const groupSelection = (rows: AppResidue[]) => {
    const selectable = rows.filter((r) => r.risk !== "audit");
    const picked = selectable.filter((r) => selected.has(r.path)).length;
    return {
      count: selectable.length,
      all: selectable.length > 0 && picked === selectable.length,
      some: picked > 0,
    };
  };

  const toggleGroup = (rows: AppResidue[], on: boolean) => {
    setSelected((prev) => {
      const next = new Set(prev);
      for (const r of rows) {
        if (r.risk === "audit") continue;
        if (on) next.add(r.path);
        else next.delete(r.path);
      }
      return next;
    });
  };

  const selectedPaths = [...selected];
  const riskBadge = (risk: Risk) =>
    risk === "confirm"
      ? { label: tt("低风险"), cls: "bg-regenerable-soft text-regenerable" }
      : risk === "review"
        ? { label: tt("需复核"), cls: "bg-redownload-soft text-redownload" }
        : { label: tt("仅审计"), cls: "bg-surface-2 text-text-muted" };

  if (!enabled) {
    return (
      <EmptyState
        title={tt("残留清理未开启")}
        description={tt("开启后，这里会列出已卸载应用遗留的数据目录。清理一律进回收站，可撤销。")}
        actionLabel={tt("启用残留清理")}
        onAction={() => useSettingsStore.getState().update("appResidueEnabled", true)}
      />
    );
  }

  return <>
    <ToolPageShell
      title={tt("卸载残留")}
      subtitle={loading ? <ScanState tone="inline" title={tt("正在扫描残留…")} /> : tt("已卸载应用遗留的数据目录；一律进回收站，可撤销")}
      divided={false}
      actions={<>
        {lastResult?.undoable && <Button variant="ghost" icon={Undo2} size="sm" spinning={undoing} disabled={undoing} onClick={() => void runUndo()}>{undoing ? tt("撤销中…") : tt("撤销上次清理")}</Button>}
        {justCleaned && <span className="inline-flex items-center gap-1 rounded-full bg-regenerable-soft px-2 py-1 text-xs text-regenerable"><CheckCircle2 size={13} />{tt("已清理")}</span>}
        {(loading || items.length > 0) && <Button variant="primary" icon={RefreshCw} size="sm" spinning={loading} disabled={loading} onClick={() => void load()}>{tt("重新扫描")}</Button>}
      </>}
      toolbar={<div className="flex flex-wrap items-center gap-2">
        {([["all", tt("全部")], ["confirm", tt("低风险")], ["review", tt("需复核")], ["audit", tt("仅审计")]] as const).map(([key, label]) => (
          <button key={key} type="button" onClick={() => setFilter(key)} className={toolTabClass(filter === key)}>
            {label} <span className="ml-1 text-2xs opacity-70">{key === "all" ? items.length : items.filter((r) => r.risk === key).length}</span>
          </button>
        ))}
      </div>}
      footer={<>
        <span className="text-xs text-text-muted">{tt("已选择")} <strong className="tabular text-text">{selected.size}</strong> {tt("项")}</span>
        <div className="flex items-center gap-2">
          <Button variant="ghost" size="sm" disabled={selectableVisible.length === 0} onClick={toggleAll}>
            {allVisibleSelected ? tt("取消全选") : tt("全选")}
          </Button>
          <Button variant="danger" icon={Trash2} disabled={selected.size === 0} onClick={() => setConfirmOpen(true)}>{tt("清理所选")}</Button>
        </div>
      </>}
    >
      {loading && <ScanState title={tt("正在扫描卸载残留")} description={tt("按应用 Bundle ID 归组，只读取数据目录")} rows={5} />}
      {!loading && groups.map(([bundle, rows]) => {
        const bundleId = rows.find((r) => r.bundleId)?.bundleId ?? "";
        const cleanableCount = rows.filter((r) => r.risk !== "audit").length;
        const groupSel = groupSelection(rows);
        return (
          <div key={bundle}>
            <div className="flex items-center gap-2 border-b border-border bg-surface-2/40 px-5 py-2">
              <TriStateCheckbox
                checked={groupSel.all}
                indeterminate={groupSel.some && !groupSel.all}
                disabled={groupSel.count === 0}
                onChange={() => toggleGroup(rows, !groupSel.all)}
                label={tt("全选 {name} 的可清理项", { name: bundle })}
              />
              <ShieldAlert size={14} className="shrink-0 text-text-muted" />
              <span className="truncate text-sm font-medium">{bundle}</span>
              {bundleId && <code className="truncate text-2xs text-text-muted">{bundleId}</code>}
              <span className="ml-auto flex shrink-0 items-center gap-2">
                {bundleId && (
                  <Button
                    variant="ghost"
                    icon={EyeOff}
                    size="sm"
                    className="h-7 min-w-[64px] shrink-0 px-2 text-2xs"
                    spinning={ignoring === bundleId}
                    disabled={ignoring === bundleId}
                    onClick={() => void ignoreBundle(bundleId)}
                  >
                    {tt("忽略")}
                  </Button>
                )}
              </span>
            </div>
            {rows.map((r) => {
              const badge = riskBadge(r.risk);
              const dir = dirOf(r.path);
              return (
                <label key={r.path} className={`${toolRowBase} grid grid-cols-[32px_minmax(220px,2fr)_110px_minmax(120px,1fr)] items-center gap-3 border-b border-border/60 ${selected.has(r.path) ? "bg-accent-soft/30" : ""}`}>
                  <input
                    type="checkbox"
                    checked={selected.has(r.path)}
                    disabled={r.risk === "audit"}
                    onChange={() =>
                      setSelected((prev) => {
                        const next = new Set(prev);
                        if (next.has(r.path)) next.delete(r.path);
                        else next.add(r.path);
                        return next;
                      })
                    }
                    aria-label={r.path}
                  />
                  <span className="min-w-0">
                    <Hint content={r.path}><code className="block truncate font-mono text-xs text-text">{r.path}</code></Hint>
                    <span className="mt-0.5 block truncate text-2xs text-text-muted">{dir}</span>
                  </span>
                  <span className={`w-fit rounded-full px-2 py-0.5 text-2xs ${badge.cls}`}>{badge.label}</span>
                  <span className="truncate text-2xs text-text-muted">
                    {r.risk === "audit" ? tt("涉及共享或自启动数据，请人工确认") : cleanableCount > 0 ? tt("清理后进回收站，可撤销") : ""}
                  </span>
                </label>
              );
            })}
          </div>
        );
      })}
      {!loading && items.length === 0 && (
        <ToolEmptyState
          title={tt("未发现卸载残留，或已在忽略名单中")}
          description={tt("重新扫描或调整筛选条件后查看结果。")}
          action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("重新扫描")}</Button>}
        />
      )}
    </ToolPageShell>

    {/* 确认抽屉：与卸载确认同款交互，重申回收站语义与审计级排除。 */}
    <Drawer open={confirmOpen} onClose={() => setConfirmOpen(false)} title={tt("确认清理残留")}>
      <div className="flex min-h-0 flex-1 flex-col">
        <div className="min-h-0 flex-1 overflow-auto px-5 py-4">
          <div className="mb-3 rounded-lg bg-surface-2 px-3 py-2 text-xs text-text-secondary">
            {tt("全部经系统回收站删除，可撤销。执行前会再次校验应用是否已被重装。")}
          </div>
          {selectedPaths.map((p) => (
            <div key={p} className="border-b border-border/60 py-3">
              <Hint content={p}><code className="block break-all text-2xs text-text-secondary">{p}</code></Hint>
            </div>
          ))}
        </div>
        <div className="flex justify-end gap-2 border-t border-border px-5 py-4">
          <Button variant="ghost" onClick={() => setConfirmOpen(false)}>{tt("取消")}</Button>
          <Button variant="danger" icon={running ? Loader2 : Trash2} spinning={running} disabled={running} onClick={() => void runClean()}>
            {running ? tt("清理中…") : tt("清理（{n} 项）", { n: selected.size })}
          </Button>
        </div>
      </div>
    </Drawer>
  </>;
}
