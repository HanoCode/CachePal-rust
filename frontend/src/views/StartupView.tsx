import { useCallback, useEffect, useMemo, useState } from "react";
import { ChevronRight, RefreshCw, Search, ShieldAlert, Sparkles, Terminal } from "lucide-react";
import { Button } from "@/components/Button";
import { EmptyState } from "@/components/EmptyState";
import { Drawer } from "@/components/Drawer";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { ToolPageShell, toolIconClass, toolRowClass, toolTabClass } from "@/components/ToolPageShell";
import { AIExplainPanel, type ExplainSubject } from "@/components/AIExplainPanel";
import { ScanState } from "@/components/ScanState";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import { fetchStartupItems, toggleStartupItem, explainStartupItem, explainStartupOverview, type StartupItem, type StartupAIItem, type StartupAIOverview } from "@/services/api";
import { Hint } from "@/components/Hint";

type Filter = "all" | "enabled" | "disabled" | "remaining";

function AppIcon({ item }: { item: StartupItem }) {
  return item.iconDataUrl ? (
    <img src={item.iconDataUrl} alt="" className="size-8 shrink-0 rounded-lg object-cover shadow-sm" />
  ) : (
    <span className={`${toolIconClass} border border-border bg-surface-2 text-text-muted`}><Terminal size={16} /></span>
  );
}

function statusLabel(item: StartupItem, t: ReturnType<typeof useT>) {
  if (item.unknown) return t("状态未知");
  return item.disabled ? t("已禁用") : t("已启用");
}

export function StartupView() {
  const settings = useSettingsStore((s) => s.settings);
  const tt = useT();
  const showToast = useToastStore((s) => s.show);
  const enabled = settings.sysmaintStartup === true;
  const [items, setItems] = useState<StartupItem[]>([]);
  const [denied, setDenied] = useState(false);
  const [supported, setSupported] = useState(true);
  const [loading, setLoading] = useState(false);
  const [busyLabel, setBusyLabel] = useState<string | null>(null);
  const [filter, setFilter] = useState<Filter>("all");
  const [query, setQuery] = useState("");
  const [detail, setDetail] = useState<StartupItem | null>(null);
  const [aiDetail, setAiDetail] = useState<Record<string, StartupAIItem>>({});
  const [aiBusyLabel, setAiBusyLabel] = useState<string | null>(null);
  const [overview, setOverview] = useState<StartupAIOverview | null>(null);
  const [overviewBusy, setOverviewBusy] = useState(false);
  const [explain, setExplain] = useState<ExplainSubject | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try { const list = await fetchStartupItems(); setDenied(list.denied); setSupported(list.supported !== false); setItems(list.items); }
    catch (e) { showToast(e instanceof Error ? e.message : String(e), "error"); }
    finally { setLoading(false); }
  }, [showToast]);

  useEffect(() => { if (enabled) void load(); }, [enabled, load]);

  const loadOverview = useCallback(async () => {
    setOverviewBusy(true);
    try { setOverview(await explainStartupOverview()); }
    catch (e) { showToast(e instanceof Error ? e.message : String(e), "error"); }
    finally { setOverviewBusy(false); }
  }, [showToast]);

  const loadItemAI = useCallback(async (item: StartupItem) => {
    if (aiDetail[item.label] || aiBusyLabel) return;
    setAiBusyLabel(item.label);
    try { const res = await explainStartupItem(item.label); setAiDetail((prev) => ({ ...prev, [item.label]: res })); }
    catch (e) { showToast(e instanceof Error ? e.message : String(e), "error"); }
    finally { setAiBusyLabel(null); }
  }, [aiDetail, aiBusyLabel, showToast]);

  useEffect(() => {
    if (enabled && !loading && items.length > 0 && !overview && !overviewBusy) void loadOverview();
  }, [enabled, loading, items.length, overview, overviewBusy, loadOverview]);

  useEffect(() => { if (detail) void loadItemAI(detail); }, [detail, loadItemAI]);

  const counts = useMemo(() => ({
    all: items.length,
    enabled: items.filter((i) => !i.disabled && !i.unknown).length,
    disabled: items.filter((i) => i.disabled).length,
    remaining: items.filter((i) => i.source === "system" || !i.canToggle).length,
  }), [items]);

  const visible = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return items.filter((item) => {
      const matchesFilter = filter === "all" || (filter === "enabled" && !item.disabled && !item.unknown) || (filter === "disabled" && item.disabled) || (filter === "remaining" && (item.source === "system" || !item.canToggle));
      const matchesQuery = !needle || [item.label, item.program, item.path, item.kind].some((v) => v.toLowerCase().includes(needle));
      return matchesFilter && matchesQuery;
    });
  }, [filter, items, query]);

  const toggle = async (item: StartupItem, enable: boolean) => {
    setBusyLabel(item.label);
    try { const res = await toggleStartupItem(item.label, enable); if (res.outcome === "ok") { showToast(res.message, "success"); void load(); } else showToast(res.message, "error"); }
    catch (e) { showToast(e instanceof Error ? e.message : String(e), "error"); }
    finally { setBusyLabel(null); }
  };

  const detailAI = detail ? aiDetail[detail.label] : undefined;

  if (!enabled || denied) return <EmptyState title={tt("启动项管理未开启")} description={tt("开启后，这里会列出开机启动项。用户级项可禁用/启用，系统级项只读。")} actionLabel={tt("启用启动项管理")} onAction={() => useSettingsStore.getState().update("sysmaintStartup", true)} />;
  if (!supported) return <EmptyState title={tt("当前平台暂不支持启动项管理")} description={tt("当前版本仅支持 macOS 启动项盘点与可逆切换；本平台不会执行任何启动项修改。")} actionLabel={tt("返回")} onAction={() => setFilter("all")} />;

  return <>
    <ToolPageShell
      title={tt("启动项管理")}
      subtitle={loading ? <ScanState tone="inline" title={tt("正在读取启动项…")} /> : tt("登录时自动运行的应用与后台服务")}
      actions={(loading || visible.length > 0) && <Button variant="primary" icon={RefreshCw} spinning={loading} disabled={loading} onClick={() => void load()}>{tt("重新扫描")}</Button>}
      toolbar={<div className="flex w-full flex-col gap-2">
        <div className="flex flex-wrap items-center gap-x-6 gap-y-2"><span className="text-md font-semibold">{items.length} {tt("个启动项")}</span><span className="text-xs text-text-muted">{tt("已启用")} <b className="ml-1 text-md text-accent">{counts.enabled}</b></span></div>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap gap-1">{(["all", "enabled", "disabled", "remaining"] as Filter[]).map((value) => <button key={value} type="button" onClick={() => setFilter(value)} className={toolTabClass(filter === value)}>{tt(value === "all" ? "全部" : value === "enabled" ? "已启用" : value === "disabled" ? "已禁用" : "残留项")} <span className="ml-1 text-2xs opacity-70">{counts[value]}</span></button>)}</div>
          <label className="flex h-[var(--control-h)] w-full max-w-[240px] items-center gap-2 rounded-lg border border-border px-2.5 text-text-muted focus-within:border-accent"><Search size={15} /><input value={query} onChange={(e) => setQuery(e.target.value)} placeholder={tt("搜索")} className="min-w-0 flex-1 bg-transparent text-xs outline-none placeholder:text-text-muted" /></label>
        </div>
        <div className="rounded-lg border border-border bg-surface-2/40 px-3 py-2.5">
          <div className="mb-1.5 flex flex-wrap items-center justify-between gap-2">
            <span className="flex items-center gap-1.5 text-xs font-semibold"><Sparkles size={14} className="text-accent" />{tt("AI 启动体检")}{overview && <span className="rounded-full bg-surface-2 px-2 py-0.5 text-2xs text-text-muted">{overview.source === "ai" ? tt("AI 生成") : tt("规则判断")}</span>}</span>
            <button type="button" onClick={() => void loadOverview()} disabled={overviewBusy} className="rounded-md px-2 py-1 text-2xs text-text-muted transition-colors hover:bg-surface-2 hover:text-text disabled:opacity-60">{overviewBusy ? tt("分析中…") : tt("重新分析")}</button>
          </div>
          <p className="text-xs leading-relaxed text-text-secondary">{overviewBusy && !overview ? tt("正在分析启动项…") : overview?.text || tt("点击分析，查看启动项构成与对登录速度的潜在影响。")}</p>
          {overview?.message && <p className="mt-1 text-2xs text-text-muted">{overview.message}</p>}
          <p className="mt-1 text-2xs text-text-muted">{tt("macOS 不提供单个启动项的实测耗时，以上为定性判断。")}</p>
        </div>
      </div>}
      footer={<>
        <span className="text-xs text-text-muted">{tt("已启用")} {counts.enabled} / {items.length} {tt("个启动项")}</span>
        <span className="hidden text-xs text-text-muted sm:inline">{tt("禁用只改变是否登录时运行，不会删除任何文件")}</span>
      </>}
    >
      {loading ? (
        <ScanState title={tt("正在读取启动项")} description={tt("只读枚举登录时自动运行的应用与后台服务")} rows={5} />
      ) : (
        visible.map((item) => <article key={item.label} className="transition-colors hover:bg-surface-2/30"><div className={toolRowClass}><button type="button" onClick={() => setDetail(item)} className="flex min-w-0 flex-1 items-center gap-3 text-left"><AppIcon item={item} /><span className="min-w-0"><span className="flex flex-wrap items-center gap-2"><strong className="truncate text-md">{item.label}</strong><span className="rounded-full bg-surface-2 px-2 py-0.5 text-2xs text-text-muted">{item.kind || (item.source === "system" ? tt("系统后台启动项") : tt("用户后台启动项"))}</span></span><Hint content={item.program || item.path}><span className="mt-1 block truncate text-xs text-text-muted">{item.program || item.path}</span></Hint></span></button><span className={`hidden rounded-full px-2 py-0.5 text-2xs md:inline ${item.disabled ? "bg-surface-2 text-text-muted" : item.unknown ? "bg-redownload-soft text-redownload" : "bg-regenerable-soft text-regenerable"}`}>{statusLabel(item, tt)}</span>{item.canToggle && !item.unknown ? <button type="button" role="switch" aria-checked={!item.disabled} aria-label={`${item.label} ${tt("启用")}`} disabled={busyLabel === item.label} onClick={() => void toggle(item, item.disabled)} className={`relative h-6 w-11 shrink-0 rounded-full p-1 transition-colors ${item.disabled ? "bg-border" : "bg-accent"}`}><span className={`block size-4 rounded-full bg-white shadow transition-transform ${item.disabled ? "translate-x-0" : "translate-x-5"}`} /></button> : <span className="flex shrink-0 items-center gap-1 text-2xs text-text-muted"><ShieldAlert size={13} />{tt("仅查看")}</span>}<button type="button" aria-label={tt("AI 解读")} title={tt("AI 解读")} onClick={() => setExplain({ title: item.label, facts: { name: item.label, kind: item.kind, source: item.source, disabled: item.disabled, loaded: item.loaded, canToggle: item.canToggle, appleSystem: item.appleSystem } })} className="rounded p-1 text-text-muted hover:text-accent"><Sparkles size={15} /></button><button type="button" aria-label={tt("查看详情")} onClick={() => setDetail(item)} className="rounded p-1 text-text-muted hover:bg-surface-2 hover:text-text"><ChevronRight size={16} /></button></div></article>)
      )}
      {!loading && visible.length === 0 && (
        <ToolEmptyState
          title={tt(query ? "没有匹配的启动项" : "没有发现启动项")}
          description={tt("重新扫描或调整筛选条件后查看结果。")}
          action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("重新扫描")}</Button>}
        />
      )}
    </ToolPageShell>
    <Drawer
      open={detail !== null}
      onClose={() => setDetail(null)}
      title={
        <BreadcrumbBack
          parent={tt("nav.startup")}
          current={detail?.label ?? tt("启动项详情")}
          onBack={() => setDetail(null)}
          size={12}
        />
      }
    >
      {detail && <div className="space-y-5"><div className="flex items-center gap-3"><AppIcon item={detail} /><div><h2 className="font-semibold">{detail.label}</h2><p className="text-xs text-text-muted">{detail.kind || (detail.source === "system" ? tt("系统后台启动项") : tt("用户后台启动项"))}</p></div></div><dl className="grid grid-cols-[90px_1fr] gap-y-3 text-sm"><dt className="text-text-muted">{tt("启动位置")}</dt><dd className="break-all font-mono text-xs">{detail.path || tt("未提供")}</dd><dt className="text-text-muted">{tt("启动命令")}</dt><dd className="break-all font-mono text-xs">{[detail.program, detail.arguments].filter(Boolean).join(" ") || tt("未提供")}</dd><dt className="text-text-muted">{tt("状态")}</dt><dd>{detail.loaded ? tt("当前已加载") : detail.disabled ? tt("已禁用") : tt("未加载或状态不可得")}</dd><dt className="text-text-muted">{tt("说明")}</dt><dd className="text-text-secondary">{detail.canToggle ? tt("切换只改变登录时是否运行，不会删除程序文件") : detail.appleSystem || detail.source === "system" ? tt("系统组件受保护，仅提供查看") : tt("当前平台不支持修改此项")}</dd></dl>
        <section className="rounded-lg border border-border bg-surface-2/40 p-3">
          <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
            <h3 className="flex items-center gap-1.5 text-xs font-semibold"><Sparkles size={14} className="text-accent" />{tt("AI 分析")}{detailAI && <span className="rounded-full bg-surface-2 px-2 py-0.5 text-2xs text-text-muted">{detailAI.source === "ai" ? tt("AI 生成") : tt("规则判断")}</span>}</h3>
            <button type="button" disabled={aiBusyLabel === detail.label} onClick={() => setAiDetail((prev) => { const next = { ...prev }; delete next[detail.label]; return next; })} className="rounded-md px-2 py-1 text-2xs text-text-muted transition-colors hover:bg-surface-2 hover:text-text disabled:opacity-60">{aiBusyLabel === detail.label ? tt("分析中…") : tt("重新分析")}</button>
          </div>
          {aiBusyLabel === detail.label && !detailAI ? <p className="text-xs text-text-muted">{tt("正在分析…")}</p> : detailAI ? (
            <dl className="grid grid-cols-[76px_1fr] gap-y-2 text-xs">
              <dt className="text-text-muted">{tt("作用")}</dt><dd>{detailAI.function}</dd>
              <dt className="text-text-muted">{tt("开启影响")}</dt><dd>{detailAI.enableEffect}</dd>
              <dt className="text-text-muted">{tt("关闭影响")}</dt><dd>{detailAI.disableEffect}</dd>
              <dt className="text-text-muted">{tt("启动耗时")}</dt><dd>{detailAI.bootImpact}</dd>
              <dt className="text-text-muted">{tt("建议")}</dt><dd className="text-accent">{detailAI.advice}</dd>
            </dl>
          ) : <p className="text-xs text-text-muted">{tt("尚未分析")}</p>}
          {detailAI?.message && <p className="mt-2 text-2xs text-text-muted">{detailAI.message}</p>}
        </section></div>}
    </Drawer>
    {explain && <AIExplainPanel subject={explain} onClose={() => setExplain(null)} />}
  </>;
}
