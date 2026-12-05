import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { CheckCircle2, ChevronRight, Copy, Download, ExternalLink, Loader2, RefreshCw, Search, Trash2, Undo2, PackageOpen } from "lucide-react";
import { Button } from "@/components/Button";
import { Drawer } from "@/components/Drawer";
import { Modal } from "@/components/Modal";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { EmptyState } from "@/components/EmptyState";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { ToolPageShell, toolRowBase, toolTabClass } from "@/components/ToolPageShell";
import { ScanState } from "@/components/ScanState";
import { formatBytes } from "@/lib/format";
import { copyText } from "@/lib/clipboard";
import { bingSearchUrl, openExternal } from "@/lib/links";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import { Events } from "@wailsio/runtime";
import {
  appSize,
  cancelUninstallScan,
  executeOfficialUninstall,
  fetchInstalledApps,
  fetchCachedInstalledApps,
  startUninstallScan,
  undoUninstall,
  uninstallApp,
  upgradeApp,
  type AppUpdateInfo,
  type InstalledApp,
  type UninstallResult,
} from "@/services/api";
import { Hint } from "@/components/Hint";

const UPDATE_SOURCE_LABEL: Record<string, string> = {
  mas: "Mac App Store",
  brew: "Homebrew cask",
  sparkle: "Sparkle",
  electron: "Electron",
};

const UPDATE_ACTION_HINT: Record<string, string> = {
  brew: "将执行 Homebrew 升级。",
  "open-store": "将打开 Mac App Store 的更新页面。",
  "open-app": "将打开应用内的更新入口。",
};

function normalizeInstalledApp(value: Partial<InstalledApp> | null | undefined): InstalledApp {
  return {
    name: value?.name ?? "未知应用",
    path: value?.path ?? "",
    bundleId: value?.bundleId ?? "",
    version: value?.version ?? "",
    installedAt: value?.installedAt,
    lastUsedAt: value?.lastUsedAt,
    sizeBytes: value?.sizeBytes,
    iconDataUrl: value?.iconDataUrl,
    detailsPending: value?.detailsPending ?? true,
    running: value?.running === true,
    runningKnown: value?.runningKnown === true,
    protected: value?.protected === true,
    metadataError: value?.metadataError,
    installSource: value?.installSource,
    publisher: value?.publisher,
    installLocation: value?.installLocation,
    description: value?.description,
    uninstallGuide: value?.uninstallGuide ?? [],
    canUninstall: value?.canUninstall === true,
    uninstallMode: value?.uninstallMode ?? "unsupported",
    leftovers: value?.leftovers ?? [],
  };
}

/**
 * 应用卸载页（系统维护模块 M4，docs/sysmaint-design.md §3.4）。
 * 本体 + 残留列清单（可逐项取消勾选）→ 确认抽屉 → 回收站。
 * 运行中/受保护应用只展示不可卸载；后端对清单外路径拒绝（双保险）。
 */
export function UninstallView({ updates, onRescanUpdates }: { updates: AppUpdateInfo[]; onRescanUpdates: () => void | Promise<void> }) {
  const settings = useSettingsStore((s) => s.settings);
  const tt = useT();
  const showToast = useToastStore((s) => s.show);

  const enabled = settings.sysmaintUninstall === true;
  const [apps, setApps] = useState<InstalledApp[]>([]);
  const [denied, setDenied] = useState(false);
  const [supported, setSupported] = useState(true);
  const [platform, setPlatform] = useState("");
  const [scanError, setScanError] = useState<string | null>(null);
  const [scanProgress, setScanProgress] = useState<{ taskId: string; done: number; total: number; current: string } | null>(null);
  const scanTask = useRef<string | null>(null);
  const sizeTask = useRef<string | null>(null); // size 回填晚于 done，独立记录 taskId
  const hasApps = useRef(false);
  const [loading, setLoading] = useState(false);
  const [detail, setDetail] = useState<InstalledApp | null>(null);
  const [sizes, setSizes] = useState<Record<string, number>>({});
  const sizeRequested = useRef<Set<string>>(new Set());
  // 卸载目标：app path + 勾选的残留路径
  const [target, setTarget] = useState<InstalledApp | null>(null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [running, setRunning] = useState(false);
  const [lastResult, setLastResult] = useState<UninstallResult | null>(null);
  const [undoing, setUndoing] = useState(false);
  const [justUninstalled, setJustUninstalled] = useState(false);
  const [officialRunning, setOfficialRunning] = useState(false);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<"all" | "available" | "running" | "blocked">("all");
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [updateTarget, setUpdateTarget] = useState<AppUpdateInfo | null>(null);
  const [upgrading, setUpgrading] = useState(false);

  /** 后台并发补齐大小：首次只渲染列表，大小随后逐项回填，不阻塞首屏。 */
  const fillSizes = useCallback((list: InstalledApp[]) => {
    const pending = list.filter((app) => app.path && app.sizeBytes === undefined && !sizeRequested.current.has(app.path));
    if (pending.length === 0) return;
    pending.forEach((app) => sizeRequested.current.add(app.path));
    let cursor = 0;
    const worker = async () => {
      while (cursor < pending.length) {
        const path = pending[cursor++].path;
        try {
          const bytes = await appSize(path);
          if (bytes > 0) setSizes((prev) => ({ ...prev, [path]: bytes }));
        } catch { /* 单项统计失败不影响列表与其余项 */ }
      }
    };
    void Promise.all(Array.from({ length: Math.min(3, pending.length) }, () => worker()));
  }, []);

  const load = useCallback(async () => {
    setLoading(true);
    setScanError(null);
    try {
      const cached = await fetchCachedInstalledApps();
      if (cached.apps.length > 0 && !hasApps.current) {
        const cachedApps = cached.apps.map(normalizeInstalledApp);
        setApps(cachedApps);
        fillSizes(cachedApps); // 缓存路径无扫描事件：首屏先出，大小后台补齐
        hasApps.current = true;
        setPlatform(cached.platform ?? "");
        setSupported(cached.supported !== false);
        setDenied(cached.denied === true);
      }
      if (cached.apps.length === 0) {
        const taskId = await startUninstallScan();
        if (taskId) {
          scanTask.current = taskId;
          return;
        }
        const list = await fetchInstalledApps();
        setDenied(list.denied);
        setSupported(list.supported !== false);
        setPlatform(list.platform ?? "");
        setScanError(list.error ?? null);
        const fallbackApps = (list.apps ?? []).map(normalizeInstalledApp);
        setApps(fallbackApps);
        fillSizes(fallbackApps); // 兜底路径同样异步补齐
        hasApps.current = true;
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      if (!scanTask.current) setLoading(false);
    }
  }, [fillSizes, showToast]);

  useEffect(() => {
    if (!enabled) return;
    const unwrap = (event: any) => {
      const raw = event?.data ?? event;
      return Array.isArray(raw) ? raw[0] : raw;
    };
    // 注意：下面三个必须是普通函数，不能写成 `Events.On(...)`。
    // 真正的订阅在末尾统一做（offStart/offItem/offSize），否则每个事件会
    // 注册两个 listener，且只有后一组会被清理——卸载后前一组泄漏。
    const onStart = (event: any) => {
      const p = unwrap(event);
      if (!p?.taskId) return;
      scanTask.current = p.taskId;
      sizeTask.current = p.taskId;
      setLoading(true);
      setScanProgress({ taskId: p.taskId, done: p.done ?? 0, total: p.total ?? 0, current: p.current ?? "" });
      setApps((previous) => previous);
    };
    const onSize = (event: any) => {
      const p = unwrap(event);
      if (!p?.taskId || p.taskId !== sizeTask.current || !p.path || typeof p.bytes !== "number") return;
      sizeRequested.current.add(p.path);
      setSizes((prev) => (prev[p.path] === undefined ? { ...prev, [p.path]: p.bytes } : prev));
    };
    const onItem = (event: any) => {
      const payload = unwrap(event);
      const p = payload?.progress;
      if (!p || p.taskId !== scanTask.current || !payload.app) return;
      setApps((previous) => {
        const next = [...previous.filter((app) => app.path !== payload.app.path), normalizeInstalledApp(payload.app)];
        hasApps.current = next.length > 0;
        return next.sort((a, b) => a.name.localeCompare(b.name));
      });
      setScanProgress({ taskId: p.taskId, done: p.done ?? 0, total: p.total ?? 0, current: p.current ?? "" });
    };
    const finish = (event: any) => {
      const payload = unwrap(event);
      const p = payload?.progress ?? payload;
      if (!p || p.taskId !== scanTask.current) return;
      if (Array.isArray(payload?.apps)) setApps(payload.apps.map(normalizeInstalledApp));
      if (typeof payload?.supported === "boolean") setSupported(payload.supported);
      if (typeof payload?.platform === "string") setPlatform(payload.platform);
      if (payload?.error) setScanError(payload.error);
      setScanProgress(null);
      setLoading(false);
      if (p.phase === "error") setScanError(p.error || tt("应用扫描失败"));
      if (p.phase === "cancelled") showToast(tt("扫描已取消"), "info");
      scanTask.current = null;
    };
    const onError = (event: any) => {
      const p = unwrap(event);
      if (!p || p.taskId !== scanTask.current) return;
      setScanError(p.error || tt("应用扫描失败"));
      setLoading(false);
      setScanProgress(null);
      scanTask.current = null;
    };
    const offStart = Events.On("sysmaint:uninstall:start", onStart);
    const offItem = Events.On("sysmaint:uninstall:item", onItem);
    const offSize = Events.On("sysmaint:uninstall:size", onSize);
    const offDone = Events.On("sysmaint:uninstall:done", finish);
    const offComplete = Events.On("sysmaint:uninstall:complete", finish);
    const offError = Events.On("sysmaint:uninstall:error", onError);
    return () => {
      try { offStart?.(); offItem?.(); offSize?.(); offDone?.(); offComplete?.(); offError?.(); } catch { /* Wails cleanup is best effort. */ }
    };
  }, [enabled, showToast, tt]);

  useEffect(() => {
    if (enabled) {
      // The event subscription above is installed before StartScan is called.
      void load();
    }
  }, [enabled, load]);

  const cancelScan = useCallback(() => {
    void cancelUninstallScan();
  }, []);

  const refreshScan = useCallback(() => {
    void (async () => {
      const taskId = await startUninstallScan();
      if (taskId) {
        scanTask.current = taskId;
        sizeTask.current = taskId;
        setSizes({});
        sizeRequested.current.clear();
        setLoading(true);
      }
      void onRescanUpdates();
    })();
  }, [onRescanUpdates]);

  const copyGuide = useCallback(async (app: InstalledApp) => {
    const guide = app.uninstallGuide?.filter(Boolean).join("\n") || "打开系统设置中的应用卸载入口";
    const copied = await copyText(guide);
    if (copied) showToast(tt("官方卸载指引已复制"), "success");
  }, [showToast, tt]);

  /** 惰性取大小：首次展开或点击统计时调用。 */
  const loadSize = useCallback(
    async (path: string) => {
      if (sizes[path] !== undefined) return;
      const v = await appSize(path);
      setSizes((prev) => ({ ...prev, [path]: v }));
    },
    [sizes],
  );

  const openConfirm = useCallback(
    (app: InstalledApp) => {
      setTarget(app);
      // 默认勾选规则由后端下发（LeftoverDTO.autoSelect）：本地推断的残留默认
      // 勾选；上游软件信息库声明的路径默认不勾选，需用户显式选择。
      setChecked(new Set(app.leftovers.filter((l) => l.autoSelect).map((l) => l.path)));
      void loadSize(app.path);
    },
    [loadSize],
  );

  const runUninstall = useCallback(async () => {
    if (!target) return;
    setRunning(true);
    try {
      const result = await uninstallApp(target.path, [...checked]);
      setLastResult(result);
      setTarget(null);
      if (result.deletedCount > 0) {
        setJustUninstalled(true);
        setTimeout(() => setJustUninstalled(false), 1300);
        showToast(tt("已卸载 {n} 项，可从回收站还原", { n: result.deletedCount }));
        void load();
      } else if (result.failedCount > 0) {
        showToast(tt("卸载失败，见逐项原因"), "error");
      } else {
        showToast(tt("没有项被移除"), "info");
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setRunning(false);
    }
  }, [target, checked, load, showToast, tt]);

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

  const runOfficialUninstall = useCallback(async () => {
    if (!target) return;
    setOfficialRunning(true);
    try {
      const result = await executeOfficialUninstall(target.path);
      showToast(result.note || tt("官方卸载未完成"), result.status === "completed" ? "success" : "error");
      if (result.status === "completed") {
        setTarget(null);
        void load();
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setOfficialRunning(false);
    }
  }, [target, load, showToast, tt]);

  const filteredApps = apps.filter((app) => {
    const text = `${app.name} ${app.bundleId} ${app.installSource ?? ""}`.toLowerCase();
    if (query.trim() && !text.includes(query.trim().toLowerCase())) return false;
    if (filter === "available") return !app.running && app.canUninstall && !app.protected;
    if (filter === "running") return app.running;
    if (filter === "blocked") return app.protected || !app.canUninstall || app.running;
    return true;
  });
  const totalBytes = apps.reduce((sum, app) => sum + (app.sizeBytes ?? sizes[app.path] ?? 0), 0);
  const selectableApps = filteredApps.filter((app) => !app.running && app.canUninstall && !app.protected);
  const allVisibleSelected = selectableApps.length > 0 && selectableApps.every((app) => selected.has(app.path));

  /** 后端逐条推送的更新状态按安装路径索引，直接给卸载列表打标。 */
  const updateMap = useMemo(
    () => new Map(updates.filter((item) => item.state === "update").map((item) => [item.id, item])),
    [updates],
  );
  const detailUpdate = detail ? updateMap.get(detail.path) : undefined;

  const runUpgrade = useCallback(async () => {
    if (!updateTarget) return;
    setUpgrading(true);
    try {
      const result = await upgradeApp(updateTarget.id);
      if (result.done) {
        const name = apps.find((app) => app.path === updateTarget.id)?.name || updateTarget.id;
        showToast(tt("已启动更新：{name}", { name }), "success");
        setUpdateTarget(null);
        void onRescanUpdates();
      } else {
        showToast(result.detail || result.command || result.code || tt("更新未完成"), "error");
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setUpgrading(false);
    }
  }, [updateTarget, apps, showToast, tt, onRescanUpdates]);

  const toggleSelected = (path: string) => {
    setSelected((previous) => {
      const next = new Set(previous);
      if (next.has(path)) next.delete(path); else next.add(path);
      return next;
    });
  };

  const openSelectedConfirm = () => {
    const first = apps.find((app) => selected.has(app.path));
    if (first) openConfirm(first);
  };

  if (!enabled) {
    return (
      <EmptyState
        title={tt("应用卸载未开启")}
        description={tt("开启后，这里会列出已安装应用与卸载残留。删除一律进回收站，可撤销。")}
        actionLabel={tt("启用应用卸载")}
        onAction={() => useSettingsStore.getState().update("sysmaintUninstall", true)}
      />
    );
  }

  if (denied) {
    return (
      <EmptyState
        title={tt("应用卸载未开启")}
        description={tt("请在设置的「系统维护」分区开启后重试。")}
        actionLabel={tt("启用应用卸载")}
        onAction={() => useSettingsStore.getState().update("sysmaintUninstall", true)}
      />
    );
  }

  if (!supported || scanError) {
    return (
      <EmptyState
        title={scanError ? tt("应用扫描失败") : tt("当前平台暂不支持应用卸载")}
        description={scanError ?? tt("当前平台（{platform}）没有可用的应用清单扫描器。请使用系统自带的应用管理工具卸载应用。", { platform: platform || "unknown" })}
        actionLabel={tt("重新扫描")}
        onAction={() => void load()}
      />
    );
  }

  return <>
    <ToolPageShell
      title={tt("应用卸载")}
      subtitle={loading && scanProgress ? tt("正在扫描应用 {done}/{total}：{current}", { done: scanProgress.done, total: scanProgress.total || "…", current: scanProgress.current }) : tt("查看应用占用空间，安全移除应用及其残留数据")}
      divided={false}
      actions={<>
        {lastResult?.undoable && <Button variant="ghost" icon={Undo2} size="sm" spinning={undoing} disabled={undoing} onClick={() => void runUndo()}>{undoing ? tt("撤销中…") : tt("撤销上次卸载")}</Button>}
        {justUninstalled && <span className="inline-flex items-center gap-1 rounded-full bg-regenerable-soft px-2 py-1 text-xs text-regenerable"><CheckCircle2 size={13} />{tt("已卸载")}</span>}
        {loading ? <Button variant="secondary" icon={RefreshCw} size="sm" onClick={cancelScan}>{tt("取消扫描")}</Button> : filteredApps.length > 0 && <Button variant="primary" icon={RefreshCw} size="sm" onClick={refreshScan}>{tt("重新扫描")}</Button>}
      </>}
      toolbar={<div className="flex w-full flex-col gap-2">
        <div className="flex flex-wrap items-baseline gap-3"><span className="text-md font-semibold">{apps.length} {tt("个应用")}</span><span className="text-xs text-text-muted">{tt("估算")}</span><span className="text-lg font-semibold text-accent">{totalBytes > 0 ? formatBytes(totalBytes) : "—"}</span></div>
        <div className="flex flex-wrap items-center gap-2">
          {([['all', '全部'], ['available', '可卸载'], ['running', '正在运行'], ['blocked', '不可卸载']] as const).map(([key, label]) => (
            <button key={key} type="button" onClick={() => setFilter(key)} className={toolTabClass(filter === key)}>
              {tt(label)} <span className="ml-1 text-2xs opacity-70">{key === "all" ? apps.length : key === "available" ? apps.filter((a) => !a.running && a.canUninstall && !a.protected).length : key === "running" ? apps.filter((a) => a.running).length : apps.filter((a) => a.protected || !a.canUninstall || a.running).length}</span>
            </button>
          ))}
          <label className="ml-auto flex h-[var(--control-h)] min-w-[220px] items-center gap-2 rounded-lg border border-border bg-surface px-2.5 text-xs text-text-muted focus-within:border-border-strong">
            <Search size={15} />
            <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder={tt("搜索应用")} className="min-w-0 flex-1 bg-transparent outline-none placeholder:text-text-muted" />
          </label>
        </div>
        <div className="grid grid-cols-[32px_minmax(170px,2fr)_100px_88px_minmax(100px,1fr)_104px_152px] items-center gap-3 border-b border-border bg-surface-2/30 px-5 py-2.5 text-2xs text-text-muted">
          <input type="checkbox" checked={allVisibleSelected} onChange={() => setSelected((previous) => allVisibleSelected ? new Set([...previous].filter((path) => !selectableApps.some((app) => app.path === path))) : new Set([...previous, ...selectableApps.map((app) => app.path)]))} aria-label={tt("全选可卸载应用")} />
          <span>{tt("应用名称")}</span><span>{tt("状态")}</span><span>{tt("大小")}</span><span>{tt("安装来源")}</span><span>{tt("安装 / 使用")}</span><span>{tt("操作")}</span>
        </div>
      </div>}
      footer={<>
        <span className="text-xs text-text-muted">{tt("已选择应用")} <strong className="tabular text-text">{selected.size}</strong><span className="mx-2 text-border-strong">|</span>{tt("预计移除数据")} <strong className="tabular text-text">{formatBytes([...selected].reduce((sum, path) => { const app = apps.find((item) => item.path === path); return sum + (app?.sizeBytes ?? sizes[path] ?? 0); }, 0))}</strong></span>
        <Button variant="danger" icon={Trash2} disabled={selected.size === 0} onClick={openSelectedConfirm}>{tt("卸载所选应用")}</Button>
      </>}
    >
      {loading && apps.length === 0 ? (
        <ScanState
          title={tt("正在扫描已安装应用")}
          description={tt("读取应用列表与占用空间，可随时取消")}
          rows={6}
          progress={
            scanProgress && (scanProgress.total ?? 0) > 0
              ? { done: scanProgress.done, total: scanProgress.total, current: scanProgress.current }
              : null
          }
        />
      ) : (
        <>
          {apps.length > 0 && (
            <AIAnalysisCard
              mode="result"
              domain="uninstall"
              scanResult={{ apps }}
              compact
              onAdvice={(advice) => {
                // 查看/导航：定位到匹配的应用并打开详情。快照只送名字，按名字匹配。
                if (advice.action === "show_details" || advice.action === "navigate_to") {
                  const app = apps.find((item) => item.name === advice.target);
                  if (app) {
                    setDetail(app);
                    void loadSize(app.path);
                  }
                } else if (advice.action === "run_scan") {
                  void refreshScan();
                }
              }}
            />
          )}
          {filteredApps.map((app) => {
          const blocked = app.running || app.protected || !app.canUninstall;
          const update = updateMap.get(app.path);
          return (
            <div key={app.path}>
              <div className={`${toolRowBase} grid grid-cols-[32px_minmax(170px,2fr)_100px_88px_minmax(100px,1fr)_104px_152px] items-center gap-3 border-b border-border/60 ${selected.has(app.path) ? "bg-accent-soft/30" : ""}`}>
                <input type="checkbox" checked={selected.has(app.path)} disabled={blocked} onChange={() => toggleSelected(app.path)} aria-label={app.name} />
                <button type="button" className="flex min-w-0 items-center gap-3 text-left" onClick={() => { setDetail(app); void loadSize(app.path); }}>
                  <span className="flex size-10 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-border bg-surface-2">
                    {app.iconDataUrl ? <img src={app.iconDataUrl} alt="" className="size-full object-cover" /> : <PackageOpen size={20} className="text-text-muted" />}
                  </span>
                  <span className="min-w-0">
                    <span className="flex items-center gap-2"><span className="truncate font-medium">{app.name}</span>{app.detailsPending && <Loader2 size={13} className="shrink-0 animate-spin text-text-muted" />}{update && <span className="shrink-0 rounded-full bg-accent-soft px-1.5 py-0.5 text-2xs text-accent">{tt("可更新")} {update.latest || "?"}</span>}</span>
                    <span className="mt-1 flex items-center gap-1.5 text-xs text-text-muted">
                      <span className="min-w-0 flex-1 truncate">{app.bundleId}{app.version ? ` · ${tt("版本")} ${app.version}` : ""}</span>
                      {update && <span className="shrink-0 text-accent">{update.current || "?"} → {update.latest || "?"}</span>}
                    </span>
                  </span>
                </button>
                <span className="text-sm text-text-secondary">{app.running ? <span className="rounded-full bg-redownload-soft px-2 py-1 text-redownload">{tt("正在运行")}</span> : app.protected || !app.canUninstall ? <span className="rounded-full bg-surface-2 px-2 py-1 text-text-muted">{tt("不可卸载")}</span> : <span className="text-regenerable">{app.runningKnown ? tt("可卸载") : tt("可卸载 · 操作时复核")}</span>}</span>
                <span className="text-sm font-medium tabular">{app.sizeBytes || sizes[app.path] ? formatBytes(app.sizeBytes || sizes[app.path]) : "—"}</span>
                <span className="truncate text-xs text-text-muted">{app.installSource || tt("应用程序")}</span>
                <span className="min-w-0 text-xs leading-5 text-text-muted">
                  <Hint content={app.installedAt}><span className="block truncate">{app.installedAt || "—"}</span></Hint>
                  <Hint content={app.lastUsedAt}><span className="block truncate">{app.lastUsedAt || "—"}</span></Hint>
                </span>
                <div className="flex items-center justify-end gap-1">
                  {update && (
                    <Button
                      variant="ghost"
                      icon={Download}
                      size="sm"
                      className="h-7 min-w-[52px] shrink-0 bg-accent-soft! px-2 text-2xs text-accent! hover:bg-accent/20! hover:text-accent!"
                      onClick={(event) => {
                        event.stopPropagation();
                        setUpdateTarget(update);
                      }}
                    >
                      {tt("立即更新")}
                    </Button>
                  )}
                  {!blocked && (
                    <Button
                      variant="ghost"
                      icon={Trash2}
                      size="sm"
                      className="h-7 min-w-[64px] shrink-0 bg-destructive-soft! px-2 text-2xs text-destructive! hover:bg-destructive/20! hover:text-destructive!"
                      onClick={(event) => {
                        event.stopPropagation();
                        openConfirm(app);
                      }}
                    >
                      {tt("卸载")}
                    </Button>
                  )}
                  <button type="button" className="shrink-0 rounded p-1 text-text-muted hover:bg-surface-2 hover:text-text" onClick={() => { setDetail(app); void loadSize(app.path); }} aria-label={tt("查看详情")}><ChevronRight size={17} /></button>
                </div>
              </div>
            </div>
          );
        })
        }
        {filteredApps.length === 0 && !loading && (
          <ToolEmptyState title={tt("没有发现已安装应用")} description={tt("重新扫描或调整筛选条件后查看结果。")} action={<Button variant="primary" icon={RefreshCw} onClick={refreshScan}>{tt("重新扫描")}</Button>} />
        )}
      </>)}
    </ToolPageShell>
    <Drawer open={detail !== null} onClose={() => setDetail(null)} title={
        <BreadcrumbBack parent={tt("nav.uninstall")} current={detail?.name ?? tt("应用详情")} onBack={() => setDetail(null)} size={12} />
      }>
        {detail && <div className="space-y-5"><div className="flex items-center gap-3"><span className="flex size-12 items-center justify-center overflow-hidden rounded-xl border border-border bg-surface-2">{detail.iconDataUrl ? <img src={detail.iconDataUrl} alt="" className="size-full object-cover" /> : <PackageOpen size={22} className="text-text-muted" />}</span><div><h2 className="font-semibold">{detail.name}</h2><p className="text-xs text-text-muted">{detail.bundleId}{detail.version ? ` · ${tt("版本")} ${detail.version}` : ""}</p></div></div>{detailUpdate && <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg bg-accent-soft px-3 py-2.5"><span className="text-sm text-accent">{tt("可更新")} {detailUpdate.current || "?"} → {detailUpdate.latest || "?"}</span><Button variant="secondary" size="sm" icon={Download} className="bg-surface text-accent!" onClick={() => { setDetail(null); setUpdateTarget(detailUpdate); }}>{tt("立即更新")}</Button></div>}<div className="rounded-lg bg-surface-2 px-3 py-2.5"><p className="flex items-center gap-2 text-xs font-medium text-text-muted">{tt("简介")}{detail.descriptionSource === "upstream" && <span className="ml-2 rounded bg-surface-3 px-1.5 py-0.5 text-2xs">{tt("软件信息库")}</span>}{bingSearchUrl(detail.name) && <Hint content={tt("网络搜索")}><button type="button" className="focus-ring interactive ml-auto inline-flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-2xs text-text-secondary hover:bg-accent-soft hover:text-accent" onClick={() => void openExternal(bingSearchUrl(detail.name))} aria-label={tt("网络搜索")}><ExternalLink size={12} />{tt("网络搜索")}</button></Hint>}</p><p className="mt-1 text-sm leading-6 text-text-secondary">{detail.description || tt("暂无简介")}</p></div><dl className="grid grid-cols-[90px_1fr] gap-y-3 text-sm"><dt className="text-text-muted">{tt("安装路径")}</dt><dd className="break-all font-mono text-xs">{detail.path}</dd><dt className="text-text-muted">{tt("安装来源")}</dt><dd>{detail.installSource || tt("应用程序")}</dd><dt className="text-text-muted">{tt("安装于")}</dt><dd>{detail.installedAt || "—"}</dd><dt className="text-text-muted">{tt("上次使用")}</dt><dd>{detail.lastUsedAt || "—"}</dd><dt className="text-text-muted">{tt("安装位置")}</dt><dd>{detail.installLocation || tt("未提供")}</dd></dl>{detail.metadataError && <div className="rounded-lg bg-redownload-soft px-3 py-3 text-sm text-redownload">{detail.metadataError}</div>}<div><h3 className="mb-2 text-xs font-medium text-text-muted">{tt("残留数据")}（{detail.leftovers.length}）</h3>{detail.leftovers.length ? <div className="space-y-2">{detail.leftovers.map((leftover) => <div key={leftover.path} className="rounded-lg bg-surface-2 px-2.5 py-2"><div className="text-xs">{leftover.location}</div><code className="mt-1 block break-all text-2xs text-text-secondary">{leftover.path}</code></div>)}</div> : <p className="text-sm text-text-muted">{tt("未发现残留")}</p>}</div><div className="flex flex-wrap gap-2">{!(detail.running || detail.protected || !detail.canUninstall) && <Button variant="secondary" icon={Trash2} onClick={() => { setDetail(null); openConfirm(detail); }}>{tt("卸载")}</Button>}{detail.uninstallMode === "guide_only" && <Button variant="ghost" icon={Copy} onClick={() => void copyGuide(detail)}>{tt("复制官方指引")}</Button>}</div>{detail && detail.startupRefs && detail.startupRefs.length > 0 && (
          <div className="rounded-lg border border-border bg-surface-2 px-3 py-2.5">
            <div className="text-xs font-medium text-text-secondary">{tt("关联启动项")}</div>
            {detail.startupRefs.map((s) => (
              <div key={s.path} className="mt-1.5 text-xs text-text-muted">
                <span className="font-medium text-text">{s.label}</span>
                <span className="ml-2">{s.disabled ? tt("已禁用") : tt("开机启动")}</span>
                <span className="ml-2 break-all">{s.program}</span>
              </div>
            ))}
          </div>
        )}{detail && detail.configRefs && detail.configRefs.length > 0 && (
          <div className="rounded-lg border border-border bg-surface-2 px-3 py-2.5">
            <div className="text-xs font-medium text-text-secondary">{tt("配置引用（只提示，不自动修改）")}</div>
            {detail.configRefs.map((r, i) => (
              <Hint content={r.file}><div key={`${r.file}:${r.line}:${i}`} className="mt-1.5 break-all text-2xs text-text-muted">
                {r.file}:{r.line}
              </div></Hint>
            ))}
          </div>
        )}</div>}
      </Drawer>

      {/* 确认抽屉：本体 + 勾选残留（与主清理清单同款交互；destructive 语义由文案承担）。 */}
      <Drawer open={target !== null} onClose={() => setTarget(null)} title={tt("确认卸载")}>
        {target && (
          <div className="flex min-h-0 flex-1 flex-col">
            <div className="min-h-0 flex-1 overflow-auto px-5 py-4">
              <div className="mb-3 rounded-lg bg-surface-2 px-3 py-2 text-xs text-text-secondary">
                {tt("全部经系统回收站删除，可撤销。卸载进行中的应用会被后端拒绝。")}
              </div>
              <label className="flex items-start gap-3 border-b border-border/60 py-3">
                <input
                  type="checkbox"
                  checked
                  disabled
                  className="mt-1"
                  aria-label={target.name}
                />
                <span className="min-w-0">
                  <span className="block font-medium">{target.name}</span>
                  <code className="block truncate text-2xs text-text-muted">{target.path}</code>
                </span>
              </label>
              {target.leftovers.map((l) => (
                <label key={l.path} className="flex items-start gap-3 border-b border-border/60 py-3">
                  <input
                    type="checkbox"
                    checked={checked.has(l.path)}
                    onChange={(e) =>
                      setChecked((prev) => {
                        const next = new Set(prev);
                        if (e.target.checked) next.add(l.path);
                        else next.delete(l.path);
                        return next;
                      })
                    }
                    className="mt-1"
                    aria-label={l.path}
                  />
                  <span className="min-w-0">
                    <span className="block text-sm">
                      {l.location}
                      {l.kind === "catalog" && (
                        <span className="ml-2 rounded bg-surface-3 px-1.5 py-0.5 text-2xs text-text-muted">
                          {tt("软件信息库")}
                        </span>
                      )}
                    </span>
                    <code className="block truncate text-2xs text-text-muted">{l.path}</code>
                    {l.reason && <span className="mt-0.5 block text-2xs text-text-muted">{l.reason}</span>}
                  </span>
                </label>
              ))}
              {target.leftovers.length === 0 && (
                <div className="py-3 text-xs text-text-muted">{tt("未发现残留，仅移除应用本体")}</div>
              )}
            </div>
            <div className="flex justify-end gap-2 border-t border-border px-5 py-4">
              <Button variant="ghost" onClick={() => setTarget(null)}>
                {tt("取消")}
              </Button>
              <Button
                variant="primary"
                icon={running ? Loader2 : Trash2}
                spinning={running}
                disabled={running}
                onClick={() => void runUninstall()}
              >
                {running ? tt("卸载中…") : tt("卸载（{n} 项）", { n: 1 + checked.size })}
              </Button>
              {target.uninstallMode === "guide_only" && (target.installSource?.startsWith("Flatpak") || target.installSource === "Snap" || target.installSource?.startsWith("Windows")) && (
                <Button variant="primary" icon={officialRunning ? Loader2 : Trash2} spinning={officialRunning} disabled={officialRunning} onClick={() => void runOfficialUninstall()}>
                  {officialRunning ? tt("官方卸载中…") : tt("执行官方卸载")}
                </Button>
              )}
            </div>
          </div>
        )}
    </Drawer>

    {/* 更新明细确认弹窗：版本、来源、发行说明由后端检查时固定，前端只传应用 ID。 */}
    <Modal open={updateTarget !== null} onClose={() => setUpdateTarget(null)} label={tt("更新明细")} width={440}>
      {updateTarget && (
        <div className="space-y-4">
          <div>
            <h2 className="text-lg font-semibold">{tt("更新明细")}</h2>
            <p className="mt-1 truncate text-xs text-text-muted">{apps.find((app) => app.path === updateTarget.id)?.name || updateTarget.id}</p>
          </div>
          <dl className="grid grid-cols-[84px_1fr] gap-y-3 rounded-lg bg-surface-2 px-3 py-3 text-sm">
            <dt className="text-text-muted">{tt("当前版本")}</dt>
            <dd className="tabular">{updateTarget.current || "—"}</dd>
            <dt className="text-text-muted">{tt("最新版本")}</dt>
            <dd className="tabular text-accent">{updateTarget.latest || "—"}</dd>
            <dt className="text-text-muted">{tt("更新来源")}</dt>
            <dd>{UPDATE_SOURCE_LABEL[updateTarget.source] || updateTarget.source || "—"}</dd>
          </dl>
          {updateTarget.notesUrl && (
            <button
              type="button"
              className="focus-ring interactive inline-flex items-center gap-1 rounded text-xs text-accent hover:underline"
              onClick={() => void openExternal(updateTarget.notesUrl)}
            >
              {tt("查看更新说明")}<ExternalLink size={12} />
            </button>
          )}
          <p className="text-xs text-text-muted">{tt(UPDATE_ACTION_HINT[updateTarget.action] || "更新将由系统包管理器或应用商店完成。")}</p>
          <div className="flex justify-end gap-2 border-t border-border pt-4">
            <Button variant="ghost" onClick={() => setUpdateTarget(null)}>{tt("取消")}</Button>
            <Button variant="primary" icon={upgrading ? Loader2 : Download} spinning={upgrading} disabled={upgrading} onClick={() => void runUpgrade()}>
              {upgrading ? tt("更新中…") : tt("确认更新")}
            </Button>
          </div>
        </div>
      )}
    </Modal>
  </>;
}
