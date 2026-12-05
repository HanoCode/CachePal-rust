import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Check, CircleHelp, Download, Loader2, RefreshCw, Search } from "lucide-react";
import { Events } from "@wailsio/runtime";
import { Button } from "@/components/Button";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { EmptyState } from "@/components/EmptyState";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { ToolPageShell, toolIconClass, toolRowClass, toolTabClass } from "@/components/ToolPageShell";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import { appUpdatesSupported, cachedAppUpdates, cancelAppUpdateScan, startAppUpdateScan, upgradeApp, type AppUpdateInfo } from "@/services/api";

function appName(id: string): string {
  const base = id.split("/").pop() ?? id;
  return base.replace(/\.app$/i, "") || id;
}

const SOURCE_LABEL: Record<string, string> = {
  mas: "Mac App Store",
  brew: "Homebrew cask",
  sparkle: "Sparkle",
  electron: "Electron",
};

const REASON_LABEL: Record<string, string> = {
  "no-source": "未找到可用更新来源",
  uncomparable: "版本号无法比较",
  "bad-url": "更新地址无效",
  network: "网络请求失败",
  "rate-limited": "请求过于频繁",
  "bad-feed": "更新信息格式异常",
  "not-found": "未找到版本信息",
};

type Filter = "all" | "update" | "current" | "other";

/**
 * 应用更新页：扫描已装应用 → 从 Mac App Store / Homebrew / Sparkle /
 * Electron 检查最新版本 → 后端执行更新（brew 自动升级，其余打开更新入口）。
 * 前端只传应用 ID，命令与 URL 全部由后端在检查时固定。
 */
export function AppUpdatesView() {
  const enabled = useSettingsStore((s) => s.settings.sysmaintUninstall === true);
  const tt = useT();
  const showToast = useToastStore((s) => s.show);
  const [updates, setUpdates] = useState<AppUpdateInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [supported, setSupported] = useState(true);
  const [progress, setProgress] = useState<{ done: number; total: number; current: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [upgrading, setUpgrading] = useState<string | null>(null);
  const task = useRef<string | null>(null);

  useEffect(() => {
    let alive = true;
    void (async () => {
      try {
        const ok = await appUpdatesSupported();
        if (!alive) return;
        setSupported(ok);
        if (ok) {
          const cached = await cachedAppUpdates();
          if (alive && cached.length > 0) setUpdates(cached);
        }
      } catch {
        if (alive) setSupported(false);
      }
    })();
    return () => { alive = false; };
  }, []);

  useEffect(() => {
    const unwrap = (event: any) => {
      const raw = event?.data ?? event;
      return Array.isArray(raw) ? raw[0] : raw;
    };
    const onStart = (event: any) => {
      const p = unwrap(event);
      if (!p?.taskId) return;
      task.current = p.taskId;
      setLoading(true);
      setError(null);
      setProgress({ done: p.done ?? 0, total: p.total ?? 0, current: p.current ?? "" });
    };
    const onItem = (event: any) => {
      const payload = unwrap(event);
      const p = payload?.progress;
      if (!p || p.taskId !== task.current || !payload.update) return;
      setUpdates((previous) => [...previous.filter((item) => item.id !== payload.update.id), payload.update as AppUpdateInfo]
        .sort((a, b) => appName(a.id).localeCompare(appName(b.id))));
      setProgress({ done: p.done ?? 0, total: p.total ?? 0, current: p.current ?? "" });
    };
    const onDone = (event: any) => {
      const payload = unwrap(event);
      const p = payload?.progress ?? payload;
      if (!p || p.taskId !== task.current) return;
      if (Array.isArray(payload?.updates)) setUpdates(payload.updates);
      setProgress(null);
      setLoading(false);
      task.current = null;
      if (payload?.error || p.phase === "error") setError(payload?.error || p.error || tt("检查更新失败"));
      if (p.phase === "cancelled") showToast(tt("检查已取消"), "info");
    };
    const offs = [
      Events.On("appmgr:updates:start", onStart),
      Events.On("appmgr:updates:item", onItem),
      Events.On("appmgr:updates:done", onDone),
    ];
    return () => { try { offs.forEach((off) => off?.()); } catch { /* best effort */ } };
  }, [showToast, tt]);

  const scan = useCallback(async () => {
    setError(null);
    setUpdates([]);
    try {
      const id = await startAppUpdateScan();
      if (!id) showToast(tt("当前平台不支持应用更新，或应用管理未启用"), "error");
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    }
  }, [showToast, tt]);

  const runUpgrade = async (item: AppUpdateInfo) => {
    setUpgrading(item.id);
    try {
      const result = await upgradeApp(item.id);
      if (result.done) {
        showToast(tt("已启动更新：{name}", { name: appName(item.id) }), "success");
        void scan();
      } else {
        showToast(result.detail || result.code || tt("更新未完成"), "error");
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setUpgrading(null);
    }
  };

  const counts = useMemo(() => ({
    update: updates.filter((u) => u.state === "update").length,
    current: updates.filter((u) => u.state === "current").length,
    other: updates.filter((u) => u.state !== "update" && u.state !== "current").length,
  }), [updates]);

  const visible = useMemo(() => updates.filter((u) => {
    if (query && !appName(u.id).toLowerCase().includes(query.toLowerCase()) && !u.id.toLowerCase().includes(query.toLowerCase())) return false;
    if (filter === "update") return u.state === "update";
    if (filter === "current") return u.state === "current";
    if (filter === "other") return u.state !== "update" && u.state !== "current";
    return true;
  }), [updates, query, filter]);

  if (!enabled) {
    return <EmptyState
      title={tt("应用管理未开启")}
      description={tt("开启后，这里会扫描已安装应用并检查可用更新。")}
      actionLabel={tt("启用应用管理")}
      onAction={() => useSettingsStore.getState().update("sysmaintUninstall", true)}
    />;
  }
  if (!supported) {
    return <EmptyState
      title={tt("当前平台暂不支持应用更新")}
      description={tt("应用更新检查目前仅支持 macOS。Windows / Linux 请使用系统自带的应用商店或包管理器更新。")}
      actionLabel={tt("重新检测")}
      onAction={() => void (async () => setSupported(await appUpdatesSupported()))()}
    />;
  }

  return <>
    <ToolPageShell
      title={tt("应用更新")}
      subtitle={error
        ? <span className="text-redownload">{error}</span>
        : loading && progress
          ? <span className="inline-flex min-w-0 items-center gap-2">
            <Loader2 size={13} className="shrink-0 animate-spin text-accent" />
            <span className="truncate">{tt("正在检查更新 {done}/{total}：{current}", { done: progress.done, total: progress.total || "…", current: progress.current })}</span>
            <span className="h-1 w-20 shrink-0 overflow-hidden rounded-full bg-surface-2" role="progressbar" aria-valuenow={progress.done} aria-valuemin={0} aria-valuemax={progress.total || undefined}>
              <span className="block h-full rounded-full bg-accent transition-[width] duration-300 ease-out" style={{ width: `${progress.total > 0 ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : 0}%` }} />
            </span>
          </span>
          : tt("扫描已安装应用，检查 Mac App Store、Homebrew、Sparkle 与 Electron 的可用更新")}
      divided={false}
      actions={loading
        ? <Button variant="secondary" icon={Loader2} spinning size="sm" onClick={() => void cancelAppUpdateScan()}>{tt("取消检查")}</Button>
        : visible.length > 0 && <Button variant="primary" icon={RefreshCw} size="sm" onClick={() => void scan()}>{tt("扫描更新")}</Button>}
      toolbar={<div className="flex w-full flex-wrap items-center gap-2">
        {([["all", tt("全部"), updates.length], ["update", tt("有更新"), counts.update], ["current", tt("已是最新"), counts.current], ["other", tt("未识别"), counts.other]] as const).map(([key, label, count]) => (
          <button key={key} type="button" onClick={() => setFilter(key)} className={toolTabClass(filter === key)}>
            {label}<span className="ml-1.5 tabular text-2xs opacity-70">{count}</span>
          </button>
        ))}
        <label className="ml-auto flex h-[var(--control-h)] min-w-[220px] items-center gap-2 rounded-lg border border-border bg-surface px-2.5 text-xs text-text-muted focus-within:border-border-strong">
          <Search size={15} />
          <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder={tt("搜索应用")} className="min-w-0 flex-1 bg-transparent outline-none placeholder:text-text-muted" />
        </label>
      </div>}
      footer={<span className="text-xs text-text-muted">{tt("{n} 个应用有可用更新", { n: counts.update })}</span>}
    >
      {visible.length > 0 && (
        <AIAnalysisCard
          mode="items"
          domain="update"
          items={visible.slice(0, 80).map((item) => ({
            id: item.id,
            name: appName(item.id),
            category: item.source || "update",
            risk: item.state === "update" ? "low" : "informational",
            selectable: false,
            note: item.state === "update" ? `${item.current || "?"} → ${item.latest || "?"}` : item.reason || undefined,
          }))}
          compact
          onAdvice={(advice) => {
            if (advice.action === "run_scan") {
              void scan();
            } else if (advice.action === "show_details" || advice.action === "navigate_to") {
              setFilter("update");
            }
          }}
        />
      )}
      {visible.map((item) => {
        const isUpdate = item.state === "update";
        return <div key={item.id} className={toolRowClass}>
          <span className={`${toolIconClass} ${isUpdate ? "bg-accent-soft text-accent" : "bg-surface-2 text-text-secondary"}`}>
            {isUpdate ? <Download size={15} /> : item.state === "current" ? <Check size={15} /> : <CircleHelp size={15} />}
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <strong className="truncate text-md">{appName(item.id)}</strong>
              {item.source && <span className="shrink-0 rounded bg-surface-2 px-1.5 py-0.5 text-2xs text-text-muted">{SOURCE_LABEL[item.source] ?? item.source}</span>}
            </div>
            <p className="mt-1 truncate text-xs text-text-muted">
              {isUpdate ? `${item.current || "?"} → ${item.latest || "?"}` : item.state === "current" ? tt("已是最新版本 {version}", { version: item.current || "?" }) : REASON_LABEL[item.reason] ?? item.reason ?? tt("未知")}
            </p>
          </div>
          <div className="shrink-0">
            {isUpdate ? (
              <Button variant="secondary" size="sm" icon={Download} spinning={upgrading === item.id} disabled={upgrading === item.id || loading} onClick={() => void runUpgrade(item)}>
                {upgrading === item.id ? tt("更新中…") : item.action === "brew" ? tt("更新") : tt("前往更新")}
              </Button>
            ) : (
              <span className="text-xs text-text-muted">{item.state === "current" ? tt("无需更新") : tt("无法检查")}</span>
            )}
          </div>
        </div>;
      })}
      {!loading && visible.length === 0 && (
        <ToolEmptyState
          title={tt(updates.length === 0 ? "点击「扫描更新」开始检查已安装应用" : "没有符合条件的应用")}
          description={tt("重新扫描或调整筛选条件后查看结果。")}
          action={<Button variant="primary" icon={RefreshCw} onClick={() => void scan()}>{tt("扫描更新")}</Button>}
        />
      )}
    </ToolPageShell>
  </>;
}
