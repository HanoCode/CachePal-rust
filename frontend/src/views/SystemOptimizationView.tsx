import { useCallback, useEffect, useMemo, useState } from "react";
import { AlertTriangle, Check, HelpCircle, RefreshCw, Rocket, Shield, Sparkles, X } from "lucide-react";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { Drawer } from "@/components/Drawer";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { ToolPageShell, toolIconClass, toolRowClass, toolStatusClass, toolTabClass } from "@/components/ToolPageShell";
import { ScanState } from "@/components/ScanState";
import { Select, Switch } from "@/components/controls";
import { EmptyState } from "@/components/EmptyState";
import { useToastStore } from "@/stores/toastStore";
import { useT } from "@/lib/i18n";
import { cancelSystemOptimizationScan, executeSystemOptimization, fetchSystemOptimization, fetchSystemOptimizationPreset, prepareSystemOptimization, type OptimizationCatalog, type OptimizationChange, type OptimizationItem, type OptimizationPresetMode } from "@/services/api";

type Category = "pending" | "all" | "performance" | "productivity" | "privacy" | "storage" | "appearance";

const categoryLabels: Record<Category, string> = {
  pending: "待应用", all: "全部", performance: "性能响应", productivity: "效率体验", privacy: "隐私与干扰", storage: "存储维护", appearance: "外观偏好",
};

/** 方案语义（选中哪些项）由后端 core 计算，前端只展示名称与提交草稿。manual 表示用户手动调整。 */
type PresetMode = OptimizationPresetMode | "manual";

const presetOptions: { value: PresetMode; label: string }[] = [
  { value: "unchanged", label: "保持当前设置" },
  { value: "smart", label: "智能推荐" },
  { value: "performance", label: "性能优先" },
  { value: "privacy", label: "隐私优先" },
  { value: "manual", label: "自定义选择" },
];

export function SystemOptimizationView() {
  const t = useT();
  const toast = useToastStore((s) => s.show);
  const [catalog, setCatalog] = useState<OptimizationCatalog | null>(null);
  const [draft, setDraft] = useState<Set<string>>(new Set());
  const [mode, setMode] = useState<PresetMode>("unchanged");
  const [category, setCategory] = useState<Category>("all");
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [confirm, setConfirm] = useState<OptimizationItem[] | null>(null);
  const [detail, setDetail] = useState<OptimizationItem | null>(null);

  const scan = useCallback(async () => {
    setLoading(true);
    try {
      const next = await fetchSystemOptimization();
      if (next.cancelled) {
        toast(t("扫描已取消"), "info");
        return; // 保留上次 catalog 与草稿
      }
      setCatalog(next);
      setDraft(new Set(next.items.filter((item) => item.optimized).map((item) => item.id)));
      setMode("unchanged");
    } catch (error) { toast(error instanceof Error ? error.message : String(error), "error"); }
    finally { setLoading(false); }
  }, [toast, t]);
  useEffect(() => { void scan(); }, [scan]);

  // 方案切换：期望状态由后端计算；后端拒绝（过期扫描/未知方案）时维持当前草稿。
  const applyPreset = useCallback(async (next: OptimizationPresetMode) => {
    if (!catalog) return;
    try {
      const preset = await fetchSystemOptimizationPreset(catalog.scanId, next);
      if (next !== "unchanged" && preset.ids.length === 0) return;
      setDraft(new Set(preset.ids));
      setMode(next);
    } catch (error) { toast(error instanceof Error ? error.message : String(error), "error"); }
  }, [catalog, toast]);

  const pending = useMemo(() => (catalog?.items ?? []).filter((item) => draft.has(item.id) !== item.optimized), [catalog, draft]);
  const visible = useMemo(() => (catalog?.items ?? []).filter((item) => {
    if (!item.available) return false;
    if (category === "pending") return pending.some((change) => change.id === item.id);
    return category === "all" || item.category === category;
  }), [catalog, category, pending]);
  const counts = useMemo(() => {
    const items = catalog?.items ?? [];
    return Object.fromEntries((Object.keys(categoryLabels) as Category[]).map((key) => [key, key === "pending" ? pending.length : key === "all" ? items.filter((i) => i.available).length : items.filter((i) => i.available && i.category === key).length]));
  }, [catalog, pending]);

  const update = (item: OptimizationItem, value: boolean) => { setDraft((current) => { const next = new Set(current); value ? next.add(item.id) : next.delete(item.id); return next; }); setMode("manual"); };
  const apply = async () => {
    if (!catalog || pending.length === 0) return;
    const changes: OptimizationChange[] = pending.map((item) => ({ id: item.id, target: draft.has(item.id) ? "optimized" : "default" }));
    setSaving(true); setConfirm(null);
    try {
      const plan = await prepareSystemOptimization(catalog.scanId, changes);
      if (!plan.items?.length) { toast(t("没有可应用的变更"), "error"); return; }
      const result = await executeSystemOptimization(plan.planId);
      if (result.failed > 0) toast(t("已应用 {n} 项，{failed} 项失败", { n: result.changed, failed: result.failed }), "error");
      else toast(t("已应用 {n} 项系统优化", { n: result.changed }), "success");
      await scan();
    } catch (error) { toast(error instanceof Error ? error.message : String(error), "error"); }
    finally { setSaving(false); }
  };

  const requestApply = () => {
    const highRisk = pending.filter((item) => item.risk === "high");
    if (highRisk.length) setConfirm(highRisk); else void apply();
  };

  if (!loading && catalog && catalog.items.every((item) => !item.available)) return <EmptyState title={t("当前平台暂无可用的系统优化项")} description={t("系统优化会严格使用当前平台支持的安全设置，不会执行未知命令。") } actionLabel={t("重新扫描")} onAction={() => void scan()} />;

  return <>
    <ToolPageShell
      title={t("系统优化")}
      subtitle={loading ? <ScanState tone="inline" title={t("正在读取系统设置…")} /> : t("按你的习惯调整系统行为，所有变更都可以重新扫描后恢复")}
      actions={
        <>
          {loading && <Button variant="secondary" icon={X} onClick={() => void cancelSystemOptimizationScan()}>{t("取消扫描")}</Button>}
          {(loading || visible.length > 0) && <Button variant="primary" icon={RefreshCw} spinning={loading} disabled={loading || saving} onClick={() => void scan()}>{t("重新扫描")}</Button>}
        </>
      }
      toolbar={(Object.keys(categoryLabels) as Category[]).map((key) => <button key={key} type="button" onClick={() => setCategory(key)} className={toolTabClass(category === key)}>{t(categoryLabels[key])}<span className="ml-1.5 tabular text-2xs opacity-70">{counts[key] ?? 0}</span></button>)}
      footer={<>
        <button type="button" disabled={saving} onClick={() => setCategory("pending")} className="flex items-baseline gap-2 text-left text-sm disabled:opacity-50"><span className="text-xs text-text-muted">{t("待应用的更改")}</span><strong className="tabular">{pending.length} {t("项")}</strong></button>
        <div className="flex items-center gap-2"><span className="hidden text-xs text-text-muted sm:inline">{t("优化方案")}</span><Select<PresetMode> value={mode} onChange={(next) => { if (next !== "manual") void applyPreset(next); }} options={presetOptions.map((option) => ({ value: option.value, label: t(option.label) }))} label={t("优化方案")} /><Button variant="primary" icon={pending.length ? Sparkles : Check} disabled={!pending.length || saving} onClick={requestApply}>{saving ? t("应用中…") : pending.length ? t("应用 {n} 项变更", { n: pending.length }) : t("暂无待应用的更改")}</Button></div>
      </>}
    >
      {loading && <ScanState title={t("正在读取系统设置")} description={t("读取当前系统行为，变更后可重新扫描恢复")} rows={5} />}
      {!loading && catalog && (
        <div className="mb-3">
          <AIAnalysisCard
            mode="result"
            domain="optimization"
            scanResult={catalog}
            compact
            onAdvice={(advice) => {
              if (advice.action === "show_details" || advice.action === "navigate_to") {
                const item = catalog.items.find((i) => i.id === advice.target || i.name === advice.target);
                if (item) {
                  setDetail(item);
                }
              } else if (advice.action === "run_scan") {
                void scan();
              }
            }}
          />
        </div>
      )}
      {!loading && visible.map((item) => <OptimizationRow key={item.id} item={item} checked={draft.has(item.id)} pending={pending.some((change) => change.id === item.id)} disabled={saving} onChange={(value) => update(item, value)} onDetail={() => setDetail(item)} t={t} />)}
      {!loading && visible.length === 0 && (
        <ToolEmptyState
          title={t(category === "pending" ? "当前没有待应用的变更" : "此分类没有可用设置")}
          description={t("重新扫描或调整筛选条件后查看结果。")}
          action={<Button variant="primary" icon={RefreshCw} onClick={() => void scan()}>{t("重新扫描")}</Button>}
        />
      )}
    </ToolPageShell>
    <Modal open={confirm !== null} onClose={() => setConfirm(null)} label={t("确认高风险系统优化")} initialFocusSelector="[data-safe-action]"><div><div className="flex items-start gap-3"><span className="flex size-9 items-center justify-center rounded-lg bg-redownload-soft text-redownload"><AlertTriangle size={18} /></span><div><h2 className="text-lg font-semibold">{t("确认高风险设置")}</h2><p className="mt-1 text-sm text-text-secondary">{t("这些设置可能改变系统默认行为，请确认你了解影响")}</p></div></div><div className="mt-4 divide-y divide-border rounded-lg border border-border">{confirm?.map((item) => <div key={item.id} className="px-3 py-2.5"><div className="text-sm font-medium">{t(item.name)}</div><div className="mt-0.5 text-xs text-text-muted">{t(item.description)}</div></div>)}</div><div className="mt-5 flex justify-end gap-2"><Button variant="ghost" data-safe-action onClick={() => setConfirm(null)}>{t("取消")}</Button><Button variant="danger" onClick={() => void apply()}>{t("确认应用")}</Button></div></div></Modal>
    <Drawer open={detail !== null} onClose={() => setDetail(null)} title={
      <BreadcrumbBack parent={t("nav.optimization")} current={detail ? t(detail.name) : t("优化项详情")} onBack={() => setDetail(null)} size={12} />
    }>
      {detail && <div className="space-y-5"><div><h2 className="text-lg font-semibold">{t(detail.name)}</h2><p className="mt-1 text-sm text-text-muted">{t(detail.description)}</p></div><dl className="grid grid-cols-[90px_1fr] gap-y-3 text-sm"><dt className="text-text-muted">{t("分类")}</dt><dd>{t(categoryLabels[detail.category as Category] ?? detail.category)}</dd><dt className="text-text-muted">{t("当前状态")}</dt><dd>{detail.optimized ? t("已启用") : t("未启用")}</dd><dt className="text-text-muted">{t("影响级别")}</dt><dd className={detail.risk === "high" ? "text-redownload" : "text-text-secondary"}>{detail.risk === "high" ? t("高影响") : detail.risk === "caution" ? t("注意") : t("标准")}</dd></dl>{detail.requiresRestart && <div className="rounded-lg bg-redownload-soft px-3 py-3 text-sm text-redownload">{t("应用变更后需要重新启动相关应用才能生效")}</div>}</div>}
    </Drawer>
  </>;
}

function OptimizationRow({ item, checked, pending, disabled, onChange, onDetail, t }: { item: OptimizationItem; checked: boolean; pending: boolean; disabled: boolean; onChange: (value: boolean) => void; onDetail: () => void; t: ReturnType<typeof useT> }) {
  return <div className={`${toolRowClass} ${pending ? "bg-accent-soft/30" : ""}`}><button type="button" onClick={onDetail} className="flex min-w-0 flex-1 items-start gap-3 text-left"><span className={`mt-0.5 ${toolIconClass} ${item.risk === "caution" ? "bg-redownload-soft text-redownload" : "bg-surface-2 text-text-secondary"}`}><Rocket size={16} /></span><span className="min-w-0"><span className="flex items-center gap-2"><strong className="text-md">{t(item.name)}</strong>{item.risk !== "standard" && <span className="rounded bg-redownload-soft px-1.5 py-0.5 text-2xs text-redownload">{item.risk === "high" ? t("高影响") : t("注意")}</span>}{item.requiresRestart && <HelpCircle size={14} className="text-text-muted" aria-label={t("需要重新启动相关应用")} />}</span><span className="mt-1 block truncate text-xs text-text-muted">{t(item.description)}</span></span></button><div className="flex shrink-0 items-center gap-3"><span className={toolStatusClass(pending)}>{pending ? t(checked ? "待启用" : "待恢复") : checked ? t("已启用") : t("未启用")}</span><span onClick={(event) => event.stopPropagation()}><Switch checked={checked} onChange={onChange} label={t(item.name)} /></span><Shield size={14} className="text-text-muted" aria-label={t("由系统设置服务安全执行")} /></div></div>;
}
