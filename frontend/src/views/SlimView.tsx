import { useCallback, useEffect, useState } from "react";
import { CheckCircle2, Copy, Loader2, RefreshCw, Sparkles, X } from "lucide-react";
import { Button } from "@/components/Button";
import { EmptyState } from "@/components/EmptyState";
import { Drawer } from "@/components/Drawer";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { ToolPageShell, toolIconClass, toolRowClass } from "@/components/ToolPageShell";
import { ScanState } from "@/components/ScanState";
import { formatBytes } from "@/lib/format";
import { copyText } from "@/lib/clipboard";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import { Events } from "@wailsio/runtime";
import { fetchSlimItems, analyzeWinSxS, cancelSlimAnalyze, type SlimItem, type SlimWinSxS } from "@/services/api";

/**
 * 系统瘦身页（系统维护模块 M5，仅 Windows；docs/sysmaint-design.md §3.6）。
 * 全部条目为「测量 + 官方命令引导」：CachePal 不代跑任何开关/清理命令，
 * Guide 字段只供复制。WinSxS 分析后台跑，完成经 sysmaint:winsxs-ready 事件补推。
 * wsl2vhdx 条目列出发现的 .vhdx 虚拟磁盘；虚拟盘只涨不缩，引导先 wsl --shutdown 再压缩。
 */
export function SlimView() {
  const settings = useSettingsStore((s) => s.settings);
  const tt = useT();
  const showToast = useToastStore((s) => s.show);

  const enabled = settings.sysmaintSlim === true;
  const [items, setItems] = useState<SlimItem[]>([]);
  const [denied, setDenied] = useState(false);
  const [loading, setLoading] = useState(false);
  const [analysisDone, setAnalysisDone] = useState(false);
  const [detail, setDetail] = useState<SlimItem | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const list = await fetchSlimItems();
      setDenied(list.denied);
      setItems(list.items);
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setLoading(false);
    }
  }, [showToast]);

  useEffect(() => {
    if (enabled) void load();
  }, [enabled, load]);

  // WinSxS 分析完成事件：更新对应条目状态并清 analyzing。
  // Wails3 载荷可能经 e.data 或包一层数组送达（同 scanStore 防御性解包）。
  useEffect(() => {
    if (!enabled) return;
    const off = Events.On("sysmaint:winsxs-ready", (e: any) => {
      const raw = e?.data ?? e;
      const res = (Array.isArray(raw) ? raw[0] : raw) as SlimWinSxS | undefined;
      if (!res) return;
      setItems((prev) =>
        prev.map((it) =>
          it.id === "winsxs"
            ? { ...it, analyzing: false, statusText: res.statusText, sizeBytes: res.sizeBytes }
            : it,
        ),
      );
      setAnalysisDone(true);
      setTimeout(() => setAnalysisDone(false), 1600);
    });
    return () => { try { off(); } catch { /* ignore */ } };
  }, [enabled]);

  const copyGuide = useCallback(
    (item: SlimItem) => {
      void copyText(item.guide).then((ok) => {
        if (ok) showToast(tt("已复制官方命令，请在终端自行执行"), "success");
      });
    },
    [showToast, tt],
  );

  // WinSxS 手动重新分析：后端已在跑时返回 analyzing 状态（不重复触发）；
  // 结果仍经 sysmaint:winsxs-ready 事件推送，与后台分析共用同一更新路径。
  const [reanalyzing, setReanalyzing] = useState(false);
  const reanalyzeWinSxS = useCallback(async () => {
    setReanalyzing(true);
    setItems((prev) => prev.map((it) => (it.id === "winsxs" ? { ...it, analyzing: true } : it)));
    try {
      const res = await analyzeWinSxS();
      if (res && res.statusText && !res.statusText.includes("analyzing")) {
        // 已有现成结果时直接回填；否则等待 winsxs-ready 事件。
        setItems((prev) =>
          prev.map((it) => (it.id === "winsxs" ? { ...it, statusText: res.statusText, sizeBytes: res.sizeBytes } : it)),
        );
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
      setItems((prev) => prev.map((it) => (it.id === "winsxs" ? { ...it, analyzing: false } : it)));
    } finally {
      setReanalyzing(false);
    }
  }, [showToast]);

  // 取消 WinSxS 分析：后端杀掉 DISM 只读分析进程且不推结果，前端复位分析中状态。
  const cancelAnalyze = useCallback(() => {
    void cancelSlimAnalyze().finally(() => {
      setReanalyzing(false);
      setItems((prev) => prev.map((it) => (it.id === "winsxs" ? { ...it, analyzing: false } : it)));
      showToast(tt("分析已取消"), "info");
    });
  }, [showToast, tt]);

  if (!enabled) {
    return (
      <EmptyState
        title={tt("系统瘦身未开启")}
        description={tt("开启后，这里会测量休眠文件 / 页面文件 / WinSxS 组件存储 / WSL2 虚拟磁盘的占用。CachePal 只提供官方命令，不会代为执行。")}
        actionLabel={tt("启用系统瘦身")}
        onAction={() => useSettingsStore.getState().update("sysmaintSlim", true)}
      />
    );
  }

  if (denied) {
    return (
      <EmptyState
        title={tt("系统瘦身未开启")}
        description={tt("请在设置的「系统维护」分区开启后重试。")}
        actionLabel={tt("启用系统瘦身")}
        onAction={() => useSettingsStore.getState().update("sysmaintSlim", true)}
      />
    );
  }

  return <>
    <ToolPageShell
      title={tt("系统瘦身")}
      subtitle={loading ? <ScanState tone="inline" title={tt("正在测量…")} /> : tt("只测量与引导 · 官方命令由你自行执行")}
      actions={<>
        {loading && (
          <div className="flex items-center gap-1.5 text-xs text-text-muted" aria-hidden="true">
            <span className="loading-dot">.</span><span className="loading-dot">.</span><span className="loading-dot">.</span>
          </div>
        )}
        {(loading || items.length > 0) && <Button variant="primary" icon={RefreshCw} size="sm" spinning={loading} disabled={loading} onClick={() => void load()}>{tt("重新测量")}</Button>}
      </>}
      footer={<>
        <span className="text-xs text-text-muted">{tt("共 {n} 项测量结果", { n: items.length })}</span>
        <span className="hidden text-xs text-text-muted sm:inline">{tt("CachePal 不会代为执行任何命令")}</span>
      </>}
    >
      {loading && <ScanState title={tt("正在测量可瘦身空间")} description={tt("只测量，不执行任何命令")} rows={4} />}
      {!loading && items.map((item) => (
        <div key={item.id} className={toolRowClass}>
          <button type="button" onClick={() => setDetail(item)} className="flex min-w-0 flex-1 items-center gap-3 text-left">
            <span className={`${toolIconClass} bg-surface-2 text-text-secondary`}><Sparkles size={15} /></span>
            <span className="min-w-0">
              <span className="flex flex-wrap items-center gap-2">
                <strong className="text-md">{item.name}</strong>
                {item.sizeBytes !== undefined && item.sizeBytes > 0 && <span className="font-mono text-xs text-text-secondary">{formatBytes(item.sizeBytes)}</span>}
                {item.analyzing && <span className="inline-flex items-center gap-1 rounded bg-accent/10 px-1.5 py-0.5 text-2xs text-accent"><Loader2 size={11} className="animate-spin" />{tt("分析中…")}</span>}
                {analysisDone && item.id === "winsxs" && !item.analyzing && <span className="inline-flex items-center gap-1 rounded bg-regenerable-soft px-1.5 py-0.5 text-2xs text-regenerable"><CheckCircle2 size={11} />{tt("已完成")}</span>}
              </span>
              <span className="mt-1 block truncate text-xs text-text-muted">{item.description}</span>
              <span className="mt-0.5 block truncate text-xs text-text-secondary">{item.statusText}</span>
              {item.warning && <span className="mt-0.5 block truncate text-2xs text-redownload">{tt("注意：{w}", { w: item.warning })}</span>}
            </span>
          </button>
          {item.id === "winsxs" && (
            <>
              {(reanalyzing || item.analyzing) && (
                <Button variant="secondary" size="sm" icon={X} onClick={cancelAnalyze}>{tt("取消分析")}</Button>
              )}
              <Button
                variant="secondary"
                size="sm"
                icon={RefreshCw}
                spinning={reanalyzing || item.analyzing}
                disabled={reanalyzing || item.analyzing}
                onClick={() => void reanalyzeWinSxS()}
              >
                {tt("重新分析")}
              </Button>
            </>
          )}
          {item.guide && <Button variant="secondary" size="sm" icon={Copy} onClick={() => copyGuide(item)}>{tt("复制命令")}</Button>}
        </div>
      ))}
      {!loading && items.length === 0 && (
        <ToolEmptyState
          title={tt("系统瘦身仅支持 Windows")}
          description={tt("此功能用于测量休眠文件、页面文件、WinSxS 组件存储与 WSL2 虚拟磁盘，目前仅在 Windows 上可用。")}
          action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("重新测量")}</Button>}
        />
      )}
    </ToolPageShell>
    <Drawer open={detail !== null} onClose={() => setDetail(null)} title={
      <BreadcrumbBack parent={tt("nav.slim")} current={detail?.name ?? tt("瘦身项详情")} onBack={() => setDetail(null)} size={12} />
    }>
      {detail && <div className="space-y-5"><div><h2 className="text-lg font-semibold">{detail.name}</h2><p className="mt-1 text-sm text-text-muted">{detail.description}</p></div><div className="rounded-lg bg-surface-2 px-3 py-3 text-sm text-text-secondary">{detail.statusText}</div>{detail.warning && <div className="rounded-lg bg-redownload-soft px-3 py-3 text-sm text-redownload">{tt("注意：{w}", { w: detail.warning })}</div>}{detail.vhds && detail.vhds.length > 0 && <div><h3 className="mb-2 text-xs font-medium text-text-muted">{tt("发现的虚拟磁盘（{n}）", { n: detail.vhds.length })}</h3><ul className="space-y-1 rounded-lg bg-surface-2 px-3 py-3 text-xs text-text-secondary">{detail.vhds.map((d) => <li key={d.path} className="flex items-center justify-between gap-2"><code className="break-all">{d.path}</code><span className="shrink-0 font-mono">{formatBytes(d.sizeBytes)}</span></li>)}</ul></div>}<div><h3 className="mb-2 text-xs font-medium text-text-muted">{tt("官方命令")}</h3><code className="block break-all whitespace-pre-wrap rounded-lg bg-surface-2 px-3 py-3 text-xs text-text-secondary">{detail.guide || tt("暂无官方命令")}</code></div></div>}
    </Drawer>
  </>;
}
