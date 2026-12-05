import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronLeft, ChevronRight, RefreshCw, Search, XCircle } from "lucide-react";
import { Button } from "@/components/Button";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { EmptyState } from "@/components/EmptyState";
import { Drawer } from "@/components/Drawer";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { Modal } from "@/components/Modal";
import { ToolPageShell } from "@/components/ToolPageShell";
import { ScanState } from "@/components/ScanState";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import { fetchProcesses, killProcess, type KillOutcome, type ProcessInfo } from "@/services/api";
import { Hint } from "@/components/Hint";

const PROCESS_SNAPSHOT_TTL_MS = 5_000;
let processSnapshot: { at: number; list: Awaited<ReturnType<typeof fetchProcesses>> } | null = null;

/**
 * 进程管理页（系统维护模块 M2，docs/sysmaint-design.md §3.2）。
 * 只读清单 + 结束当前用户进程；AI agent 进程结束前强制二次确认（guard 名单联动）。
 * 列表按 CPU 降序；他人进程只展示不提供操作。
 */
export function ProcessView() {
  const settings = useSettingsStore((s) => s.settings);
  const tt = useT();
  const showToast = useToastStore((s) => s.show);

  const enabled = settings.sysmaintProcess === true;
  const [items, setItems] = useState<ProcessInfo[]>([]);
  const [page, setPage] = useState(1);
  const [pages, setPages] = useState(1);
  const [total, setTotal] = useState(0);
  const [current, setCurrent] = useState("");
  const [denied, setDenied] = useState(false);
  const [loadError, setLoadError] = useState("");
  const [loading, setLoading] = useState(false);
  const [query, setQuery] = useState("");
  const [refreshToken, setRefreshToken] = useState(0);
  // 待确认的 agent 进程：确认弹层目标；null 表示无待确认。
  const [pending, setPending] = useState<ProcessInfo | null>(null);
  const [detail, setDetail] = useState<ProcessInfo | null>(null);

  const load = useCallback(async () => {
    const cached = processSnapshot;
    if (cached && Date.now() - cached.at < PROCESS_SNAPSHOT_TTL_MS && page === cached.list.page && query === "") {
      setDenied(cached.list.denied);
      setLoadError(cached.list.error ?? "");
      setItems(cached.list.items);
      setCurrent(cached.list.current);
      setPages(cached.list.pages || 1);
      setTotal(cached.list.total || 0);
      return;
    }
    setLoading(true);
    try {
      const list = await fetchProcesses(page, 25, query);
      if (query === "") processSnapshot = { at: Date.now(), list };
      setDenied(list.denied);
      setLoadError(list.error ?? "");
      setItems(list.items);
      setCurrent(list.current);
      setPage(list.page || page);
      setPages(list.pages || 1);
      setTotal(list.total || 0);
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setLoading(false);
    }
  }, [page, query, refreshToken, showToast]);

  useEffect(() => {
    if (enabled) void load();
  }, [enabled, load]);

  /** 执行结束：先无 force 调用，NeedsConfirm 时弹层；确认后 force 重试。 */
  const runKill = useCallback(
    async (p: ProcessInfo, force: boolean) => {
      try {
        const res: KillOutcome = await killProcess(p.pid, force);
        if (res.needsConfirm) {
          setPending(p);
          return;
        }
        if (res.outcome === "ok") {
          showToast(tt("已结束 {name}（PID {pid}）", { name: p.name, pid: p.pid }), "success");
          void load(); // 清单即时失效
          // 常驻监控的进程快照是独立缓存，通知它重新采样，避免弹窗仍显示已结束进程。
          // 进程退出可能晚于 kill 返回，延迟再刷新一次以拿到退出后的清单。
          const refreshResident = () => void invoke("monitoring_refresh").catch(() => undefined);
          refreshResident();
          window.setTimeout(refreshResident, 800);
        } else {
          showToast(res.message, "error");
        }
      } catch (e) {
        showToast(e instanceof Error ? e.message : String(e), "error");
      }
    },
    [load, showToast, tt],
  );

  if (!enabled) {
    return (
      <EmptyState
        title={tt("进程管理未开启")}
        description={tt("开启后，这里会列出正在运行的进程，可结束当前用户的进程。AI agent 进程结束前会额外确认。")}
        actionLabel={tt("启用进程管理")}
        onAction={() => useSettingsStore.getState().update("sysmaintProcess", true)}
      />
    );
  }

  if (denied) {
    return (
      <EmptyState
        title={tt("进程管理未开启")}
        description={tt("请在设置的「系统维护」分区开启后重试。")}
        actionLabel={tt("启用进程管理")}
        onAction={() => useSettingsStore.getState().update("sysmaintProcess", true)}
      />
    );
  }

  if (loadError) {
    return (
      <EmptyState
        title={tt("无法读取进程清单")}
        description={loadError}
        actionLabel={tt("重试")}
        onAction={() => void load()}
      />
    );
  }

  return <>
    <ToolPageShell
      title={tt("进程")}
      subtitle={loading ? <ScanState tone="inline" title={tt("正在读取进程清单…")} /> : tt("共 {n} 个进程 · 仅可结束当前用户的进程", { n: total })}
      divided={false}
      actions={<>
        <label className="flex h-[var(--control-h)] w-56 items-center gap-2 rounded-lg border border-border bg-surface-2 px-2.5 text-text-muted focus-within:border-accent">
          <Search className="pointer-events-none size-4 shrink-0" />
          <input
            value={query}
            onChange={(e) => { setQuery(e.target.value); setPage(1); }}
            placeholder={tt("按名称 / PID / port:3000 过滤")}
            className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-text-muted"
          />
        </label>
        <Button variant="secondary" icon={RefreshCw} size="sm" disabled={loading} onClick={() => { processSnapshot = null; setRefreshToken((value) => value + 1); }}>
          {tt("刷新")}
        </Button>
      </>}
      footer={<>
        <span className="text-xs text-text-muted">{tt("第 {page} / {pages} 页 · 共 {n} 个进程", { page, pages, n: total })}</span>
        <div className="flex items-center gap-2">
          <Button variant="ghost" size="sm" icon={ChevronLeft} disabled={page <= 1 || loading} onClick={() => setPage((p) => p - 1)}>{tt("上一页")}</Button>
          <Button variant="secondary" size="sm" icon={ChevronRight} disabled={page >= pages || loading} onClick={() => setPage((p) => p + 1)}>{tt("下一页")}</Button>
        </div>
      </>}
    >
      {loading && items.length === 0 ? (
        <ScanState title={tt("正在读取进程清单")} description={tt("只读取当前用户的进程信息")} rows={8} />
      ) : (
        <>
      <div className="px-4 pt-3">
        <AIAnalysisCard
          mode="items"
          domain="process"
          items={items.map((p) => ({
            id: String(p.pid),
            name: p.name,
            category: p.agent || p.appName || "process",
            sizeBytes: p.rssBytes,
            risk: p.agent ? "confirm" : "informational",
            selectable: false,
          }))}
          compact
          onAdvice={(advice) => {
            if (advice.action === "show_details" || advice.action === "navigate_to") {
              const p = items.find((x) => String(x.pid) === advice.target || x.name === advice.target);
              if (p) setDetail(p);
            } else if (advice.action === "run_scan") {
              processSnapshot = null;
              setRefreshToken((value) => value + 1);
            }
          }}
        />
      </div>
      <table className="w-full text-sm">
        <thead>
          <tr className="border-b border-border text-left text-xs text-text-muted">
            <th className="px-4 py-2.5 font-medium">{tt("进程")}</th>
            <th className="px-4 py-2.5 font-medium">{tt("PID")}</th>
            <th className="px-4 py-2.5 font-medium">{tt("端口")}</th>
            <th className="px-4 py-2.5 text-right font-medium">{tt("CPU")}</th>
            <th className="px-4 py-2.5 text-right font-medium">{tt("内存")}</th>
            <th className="px-4 py-2.5 font-medium">{tt("启动时长")}</th>
            <th className="px-4 py-2.5 font-medium">{tt("用户")}</th>
            <th className="px-4 py-2.5" />
          </tr>
        </thead>
        <tbody>
          {items.map((p) => {
            const mine = !p.user || p.user === current;
            return (
              <tr key={p.pid} className="border-b border-border/60 last:border-0 hover:bg-surface-2/60">
                <td className="max-w-[280px] cursor-pointer px-4 py-2.5" onClick={() => setDetail(p)}>
                  <div className="flex items-center gap-2">
                    {p.iconDataUrl ? <img src={p.iconDataUrl} alt="" className="size-7 rounded-md" /> : <span className="grid size-7 place-items-center rounded-md bg-surface-2 text-xs">{p.name.slice(0, 1).toUpperCase()}</span>}
                    <span className="truncate font-medium">{p.name}</span>
                    {p.agentId && (
                      <span className="rounded bg-accent/10 px-1.5 py-0.5 text-2xs text-accent">{p.agent}</span>
                    )}
                  </div>
                  <Hint content={p.command}><div className="truncate text-2xs text-text-muted">
                    {p.command}
                  </div></Hint>
                </td>
                <td className="px-4 py-2.5 font-mono text-xs">{p.pid}</td>
                <td className="max-w-[150px] truncate px-4 py-2.5 font-mono text-xs">
                  {p.ports && p.ports.length > 0
                    ? `${p.ports.slice(0, 3).map((port) => `:${port}`).join(" ")}${p.ports.length > 3 ? ` +${p.ports.length - 3}` : ""}`
                    : "—"}
                </td>
                <td className="px-4 py-2.5 text-right font-mono text-xs">{p.cpu.toFixed(1)}%</td>
                <td className="px-4 py-2.5 text-right font-mono text-xs">{formatBytes(p.rssBytes)}</td>
                <td className="px-4 py-2.5 text-xs text-text-muted">{p.startTime || "—"}</td>
                <td className="px-4 py-2.5 text-xs">
                  {mine ? <span className="text-text-muted">{tt("当前用户")}</span> : p.user}
                </td>
                <td className="px-4 py-2.5 text-right">
                  {mine && (
                    <Button variant="ghost" icon={XCircle} size="sm" onClick={() => void runKill(p, false)}>
                      {tt("结束")}
                    </Button>
                  )}
                </td>
              </tr>
            );
          })}
          {items.length === 0 && !loading && (
            <tr>
              <td colSpan={8} className="px-4 py-10 text-center text-sm text-text-muted">
                {query ? tt("没有匹配的进程") : tt("没有正在运行的进程")}
              </td>
            </tr>
          )}
        </tbody>
      </table>
        </>
      )}
    </ToolPageShell>
    {/* agent 进程二次确认：guard 名单命中的进程在真实结束前必须过这一层。 */}
    <Modal open={pending !== null} onClose={() => setPending(null)} label={tt("确认结束进程")}>
      {pending && (
        <div className="p-5">
          <h2 className="text-lg font-semibold">{tt("确认结束 AI agent 进程")}</h2>
          <p className="mt-2 text-sm text-text-secondary">
            {tt(
              "{name} 正在运行。CachePal 的进程占用检测会否决对它缓存的清理；结束它之后，相关缓存才能被清理，但进行中的会话会中断。",
              { name: pending.name },
            )}
          </p>
          <div className="mt-4 flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setPending(null)}>
              {tt("取消")}
            </Button>
            <Button variant="primary" onClick={() => { const target = pending; setPending(null); void runKill(target, true); }}>
              {tt("结束 {pid}", { pid: pending.pid })}
            </Button>
          </div>
        </div>
      )}
    </Modal>
    <Drawer
      open={detail !== null}
      onClose={() => setDetail(null)}
      title={
        <BreadcrumbBack
          parent={tt("nav.process")}
          current={detail?.name ?? tt("进程详情")}
          onBack={() => setDetail(null)}
          size={12}
        />
      }
    >
      {detail && (
        <div className="space-y-4">
          <div className="flex items-center gap-3">
            {detail.iconDataUrl ? <img src={detail.iconDataUrl} alt="" className="size-12 rounded-xl" /> : <span className="grid size-12 place-items-center rounded-xl bg-surface-2 text-lg">{detail.name.slice(0, 1).toUpperCase()}</span>}
            <div><h2 className="font-semibold">{detail.appName || detail.name}</h2><p className="text-xs text-text-muted">PID {detail.pid}</p></div>
          </div>
          <dl className="grid grid-cols-[100px_1fr] gap-y-2 text-sm">
            <dt className="text-text-muted">{tt("命令")}</dt><dd className="break-all font-mono text-xs">{detail.command || "—"}</dd>
            <dt className="text-text-muted">{tt("监听端口")}</dt><dd className="font-mono text-xs">{detail.ports?.length ? detail.ports.map((port) => `:${port}`).join("、") : "—"}</dd>
            <dt className="text-text-muted">{tt("CPU")}</dt><dd>{detail.cpu.toFixed(1)}%</dd>
            <dt className="text-text-muted">{tt("内存")}</dt><dd>{formatBytes(detail.rssBytes)}</dd>
            <dt className="text-text-muted">{tt("启动时长")}</dt><dd>{detail.startTime || "—"}</dd>
            <dt className="text-text-muted">{tt("用户")}</dt><dd>{detail.user || tt("未知")}</dd>
          </dl>
        </div>
      )}
    </Drawer>
  </>;
}
