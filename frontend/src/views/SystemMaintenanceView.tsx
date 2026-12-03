import { useCallback, useEffect, useMemo, useState } from "react";
import { Check, ChevronRight, Loader2, RefreshCw, Shield, Sparkles, Wrench, FileSearch, Copy, MousePointerClick, Zap } from "lucide-react";
import { RefreshService } from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import type { LucideIcon } from "lucide-react";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { Drawer } from "@/components/Drawer";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { ToolPageShell, toolIconClass, toolRowClass, toolTabClass } from "@/components/ToolPageShell";
import { ScanState } from "@/components/ScanState";
import { useAppUpdates } from "@/hooks/useAppUpdates";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import { runElevatedGuide, type RuleInfo, fetchRules } from "@/services/api";
import { ProcessView } from "@/views/ProcessView";
import { StartupView } from "@/views/StartupView";
import { UninstallView } from "@/views/UninstallView";
import { SlimView } from "@/views/SlimView";
import { RegistryView } from "@/views/RegistryView";
import { ContextMenuView } from "@/views/ContextMenuView";
import { LargeFilesView } from "@/views/LargeFilesView";
import { DuplicatesView } from "@/views/DuplicatesView";

type MaintenanceTab = "maintenance" | "process" | "startup" | "uninstall" | "slim" | "registry" | "contextmenu" | "largefiles" | "dupes";
type View = { name: string };

const categories = [
  ["all", "全部"],
  ["recommended", "建议处理"],
  ["system", "系统修复"],
  ["search", "搜索与界面"],
  ["network", "网络连接"],
  ["other", "其他"],
] as const;

const moduleTabs: { id: Exclude<MaintenanceTab, "maintenance">; label: string; icon: LucideIcon; enabled: keyof ReturnType<typeof useSettingsStore.getState>["settings"] }[] = [
  { id: "uninstall", label: "应用卸载", icon: Wrench, enabled: "sysmaintUninstall" },
  { id: "startup", label: "启动项管理", icon: Wrench, enabled: "sysmaintStartup" },
  { id: "process", label: "进程管理", icon: Wrench, enabled: "sysmaintProcess" },
  { id: "slim", label: "系统瘦身", icon: Sparkles, enabled: "sysmaintSlim" },
  { id: "registry", label: "注册表清理", icon: Shield, enabled: "sysmaintRegistry" },
  { id: "contextmenu", label: "右键菜单清理", icon: MousePointerClick, enabled: "sysmaintContextMenu" },
  { id: "largefiles", label: "大文件清理", icon: FileSearch, enabled: "largeFilesEnabled" },
  { id: "dupes", label: "重复文件清理", icon: Copy, enabled: "duplicateFilesEnabled" },
];

/** 系统维护内的应用卸载入口：同样挂载后台更新检查。 */
function UninstallModule() {
  const { updates, rescan } = useAppUpdates();
  return <UninstallView updates={updates} onRescanUpdates={rescan} />;
}

export function SystemMaintenanceView({ onNavigate, onOpenSettings }: { onNavigate: (view: View) => void; onOpenSettings: () => void }) {
  const settings = useSettingsStore((state) => state.settings);
  const t = useT();
  const showToast = useToastStore((state) => state.show);
  const [tab, setTab] = useState<MaintenanceTab>("maintenance");

  if (tab !== "maintenance") {
    const item = moduleTabs.find((entry) => entry.id === tab);
    const Page = item?.id === "process" ? ProcessView : item?.id === "startup" ? StartupView : item?.id === "uninstall" ? UninstallModule : item?.id === "slim" ? SlimView : item?.id === "largefiles" ? LargeFilesView : item?.id === "dupes" ? DuplicatesView : item?.id === "contextmenu" ? ContextMenuView : RegistryView;
    return (
      <div className="flex min-h-0 flex-1 flex-col">
        <div className="flex shrink-0 items-center gap-3 border-b border-border bg-surface px-6 py-3">
          <button type="button" className="text-sm text-text-muted hover:text-accent" onClick={() => setTab("maintenance")}>{t("系统维护")}</button>
          <ChevronRight size={15} className="text-text-muted" />
          <span className="text-sm font-medium">{t(item?.label ?? "系统维护")}</span>
        </div>
        <Page />
      </div>
    );
  }

  return <MaintenanceCatalog settings={settings} t={t} showToast={showToast} onNavigate={onNavigate} onOpenSettings={onOpenSettings} onOpenModule={setTab} />;
}

function MaintenanceCatalog({ settings, t, showToast, onNavigate, onOpenSettings, onOpenModule }: { settings: ReturnType<typeof useSettingsStore.getState>["settings"]; t: ReturnType<typeof useT>; showToast: ReturnType<typeof useToastStore.getState>["show"]; onNavigate: (view: View) => void; onOpenSettings: () => void; onOpenModule: (tab: MaintenanceTab) => void }) {
  const [rules, setRules] = useState<RuleInfo[]>([]);
  const [category, setCategory] = useState<(typeof categories)[number][0]>("all");
  const [loading, setLoading] = useState(false);
  const [detail, setDetail] = useState<RuleInfo | null>(null);
  const [confirm, setConfirm] = useState<RuleInfo | null>(null);
  const [running, setRunning] = useState<string | null>(null);
  const [done, setDone] = useState<Set<string>>(new Set());
  const [refreshes, setRefreshes] = useState<{ id: string; name: string; detail: string }[]>([]);
  const [diskHealth, setDiskHealth] = useState<{ status: string; detail: string } | null>(null);
  const [refreshing, setRefreshing] = useState<string | null>(null);
  const [page, setPage] = useState(1);
  const pageSize = 10;

  const scan = useCallback(async () => {
    setLoading(true);
    try { setRules(await fetchRules()); setDone(new Set()); setPage(1); } catch (error) { showToast(error instanceof Error ? error.message : String(error), "error"); } finally { setLoading(false); }
  }, [showToast]);
  useEffect(() => { void scan(); }, [scan]);
  useEffect(() => {
    let alive = true;
    void RefreshService.Actions().then((list) => { if (alive) setRefreshes(list as typeof refreshes); }).catch(() => {});
    void RefreshService.DiskHealth().then((h) => { if (alive) setDiskHealth(h as typeof diskHealth); }).catch(() => {});
    return () => { alive = false; };
  }, []);

  const runRefresh = async (id: string, name: string) => {
    setRefreshing(id);
    try {
      const result = await RefreshService.Run(id);
      showToast(result.ok ? t("已完成：{name}", { name }) : (result.message || t("执行失败")), result.ok ? "success" : "error");
    } catch (error) {
      showToast(error instanceof Error ? error.message : String(error), "error");
    } finally {
      setRefreshing(null);
    }
  };

  // 维护页只展示后端明确提供官方引导命令的条目；分类统计必须使用同一口径。
  const eligibleRules = useMemo(() => rules.filter((rule) => rule.risk === "measure_only" && rule.noPathDelete && rule.guide.length > 0), [rules]);
  // 分类按优先级只归入一个分组，避免推荐项同时计入其它分类。
  const groupedRules = useMemo(() => {
    const groups: Record<string, RuleInfo[]> = Object.fromEntries(categories.map(([key]) => [key, []]));
    for (const rule of eligibleRules) {
      const sourceCategory = rule.category.toLowerCase();
      const group = rule.impactWarning
        ? "recommended"
        : sourceCategory.includes("system")
          ? "system"
          : sourceCategory.includes("search")
            ? "search"
            : sourceCategory.includes("network")
              ? "network"
              : "other";
      groups[group].push(rule);
    }
    groups.all = eligibleRules;
    return groups;
  }, [eligibleRules]);
  const visible = category === "all" ? eligibleRules : groupedRules[category] ?? [];
  const pageCount = Math.max(1, Math.ceil(visible.length / pageSize));
  const pagedRules = visible.slice((page - 1) * pageSize, page * pageSize);

  useEffect(() => {
    setPage(1);
  }, [category]);

  const execute = async (rule: RuleInfo) => {
    setConfirm(null); setRunning(rule.id);
    try {
      const result = await runElevatedGuide(rule.id, true);
      if (result.ok) { setDone((previous) => new Set(previous).add(rule.id)); showToast(t("已执行：{name}", { name: rule.name }), "success"); }
      else showToast(result.message || t("执行失败"), "error");
    } catch (error) { showToast(error instanceof Error ? error.message : String(error), "error"); } finally { setRunning(null); }
  };

  return <>
    <ToolPageShell
      title={t("系统维护")}
      subtitle={loading ? <ScanState tone="inline" title={t("正在扫描维护项…")} /> : t("{n} 项维护建议 · 每项单独确认", { n: visible.length })}
      actions={(loading || visible.length > 0) && <Button variant="primary" icon={RefreshCw} spinning={loading} disabled={loading} onClick={() => void scan()}>{t("重新扫描")}</Button>}
      toolbar={categories.map(([value, label]) => {
        const count = groupedRules[value]?.length ?? 0;
        return <button key={value} type="button" onClick={() => setCategory(value)} className={toolTabClass(category === value)}>{t(label)}<span className="ml-1.5 tabular text-2xs opacity-70">{count}</span></button>;
      })}
      footer={visible.length > 0 ? <>
        <span className="text-xs text-text-muted">{t("第 {page} / {pages} 页 · 共 {n} 项", { page, pages: pageCount, n: visible.length })}</span>
        <div className="flex items-center gap-2">
          <Button variant="ghost" size="sm" disabled={page <= 1} onClick={() => setPage((current) => Math.max(1, current - 1))}>{t("上一页")}</Button>
          <Button variant="secondary" size="sm" disabled={page >= pageCount} onClick={() => setPage((current) => Math.min(pageCount, current + 1))}>{t("下一页")}</Button>
        </div>
      </> : <span className="text-xs text-text-muted">{t("没有发现需要维护的项目")}</span>}
    >
      {refreshes.length > 0 && (
        <div className="border-b border-border px-5 py-3">
          <div className="mb-2 flex items-center gap-2 text-xs font-medium text-text-secondary">
            <Zap size={14} aria-hidden="true" />{t("快速刷新")}
          </div>
          {diskHealth && diskHealth.status !== "Unknown" && (
            <div className="mb-2 text-xs text-text-secondary">
              {t("磁盘健康")}：<span className="font-medium">{diskHealth.status}</span>
              <span className="ml-2 text-text-muted">{diskHealth.detail}</span>
            </div>
          )}
          <div className="flex flex-wrap gap-2">
            {refreshes.map((action) => (
              <Button
                key={action.id}
                variant="secondary"
                size="sm"
                icon={refreshing === action.id ? Loader2 : RefreshCw}
                spinning={refreshing === action.id}
                disabled={refreshing !== null}
                title={action.detail}
                onClick={() => void runRefresh(action.id, action.name)}
              >
                {action.name}
              </Button>
            ))}
          </div>
        </div>
      )}
      {loading && <ScanState title={t("正在扫描维护项")} description={t("只读检查系统状态，每项单独确认")} rows={5} />}
      {!loading && pagedRules.map((rule) => <MaintenanceRow key={rule.id} rule={rule} running={running === rule.id} completed={done.has(rule.id)} onDetail={() => setDetail(rule)} onExecute={() => setConfirm(rule)} t={t} />)}
      {!loading && visible.length === 0 && (
        <ToolEmptyState title={t("没有发现需要维护的项目")} description={t("重新扫描或调整筛选条件后查看结果。")} action={<Button variant="primary" icon={RefreshCw} onClick={() => void scan()}>{t("重新扫描")}</Button>} />
      )}
    </ToolPageShell>
    <Modal open={confirm !== null} onClose={() => setConfirm(null)} label={t("确认执行维护项")} initialFocusSelector="[data-safe-action]">
      {confirm && <div><div className="flex items-start gap-3"><span className="flex size-9 items-center justify-center rounded-lg bg-redownload-soft text-redownload"><Shield size={18} /></span><div><h2 className="text-lg font-semibold">{t("确认执行")}</h2><p className="mt-1 text-sm text-text-secondary">{confirm.name}</p></div></div><div className="mt-4 rounded-lg bg-surface-2 px-3 py-3 text-xs leading-relaxed text-text-secondary">{confirm.impact || t("该操作可能需要系统权限，请确认你了解它的影响。")}{confirm.impactWarning && <div className="mt-2 text-redownload">⚠ {confirm.impactWarning}</div>}</div><div className="mt-5 flex justify-end gap-2"><Button variant="ghost" data-safe-action onClick={() => setConfirm(null)}>{t("取消")}</Button><Button variant="danger" onClick={() => void execute(confirm)}>{t("确认执行")}</Button></div></div>}
    </Modal>
    <Drawer
      open={detail !== null}
      onClose={() => setDetail(null)}
      title={
        <BreadcrumbBack
          parent={t("nav.maintenance")}
          current={detail ? t(detail.name) : t("维护项详情")}
          onBack={() => setDetail(null)}
          size={12}
        />
      }
    >
      {detail && <div className="space-y-5"><div><h2 className="text-lg font-semibold">{t(detail.name)}</h2><p className="mt-1 text-sm text-text-muted">{t(detail.impact || "系统维护项")}</p></div>{detail.impactWarning && <div className="rounded-lg bg-redownload-soft px-3 py-3 text-sm leading-6 text-redownload">⚠ {t(detail.impactWarning)}</div>}<div><h3 className="mb-2 text-xs font-medium text-text-muted">{t("规则范围")}</h3>{detail.paths.length ? <div className="space-y-2">{detail.paths.map((path) => <code key={path} className="block break-all rounded bg-surface-2 px-2.5 py-2 text-2xs text-text-secondary">{path}</code>)}</div> : <p className="text-sm text-text-muted">{t("未提供路径范围")}</p>}</div></div>}
    </Drawer>
  </>;
}

function MaintenanceRow({ rule, running, completed, onDetail, onExecute, t }: { rule: RuleInfo; running: boolean; completed: boolean; onDetail: () => void; onExecute: () => void; t: ReturnType<typeof useT> }) {
  return <div className={toolRowClass}><button type="button" onClick={onDetail} className="flex min-w-0 flex-1 items-center gap-3 text-left"><span className={`${toolIconClass} bg-surface-2 text-text-secondary`}><Wrench size={15} /></span><span className="min-w-0"><strong className="block truncate text-md">{t(rule.name)}</strong><span className="mt-1 block truncate text-xs text-text-muted">{t(rule.impact || "系统维护项")}</span></span></button><div className="flex shrink-0 items-center gap-3">{completed ? <span className="inline-flex items-center gap-1 text-xs font-medium text-regenerable"><Check size={14} />{t("正常")}</span> : <Button variant="secondary" size="sm" disabled={running} onClick={onExecute}>{running ? t("执行中…") : t("执行")}</Button>}<button type="button" onClick={onDetail} aria-label={t("查看详情")} className="rounded p-1 text-text-muted hover:bg-surface-2"><ChevronRight size={16} /></button></div></div>;
}
