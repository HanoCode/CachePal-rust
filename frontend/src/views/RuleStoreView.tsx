import { useCallback, useEffect, useMemo, useState } from "react";
import {
  BadgeCheck,
  Check,
  ChevronLeft,
  ChevronRight,
  CircleHelp,
  Download,
  Link2,
  Pencil,
  Plus,
  RefreshCw,
  RotateCcw,
  Save,
  ScrollText,
  ShieldAlert,
  Store,
  Upload,
} from "lucide-react";
import {
  chooseRulePackFile,
  createCustomRule,
  downloadRulePack,
  fetchRuleStats,
  fetchRules,
  importLocalRulePack,
  previewRulePack,
  resetBuiltinRuleEdit,
  saveBuiltinRuleEdit,
  setRulePackEnabled,
  uninstallRulePack,
  type RemotePackInfo,
  type RuleInfo,
  type RulePackPreview,
  type RuleStatsReport,
  type RuleStoreStatus,
} from "@/services/api";
import {
  invalidateRuleStoreCache,
  loadRemotePacks,
  loadStoreStatus,
  peekRemotePacks,
  peekStoreStatus,
  subscribeRuleStoreCache,
} from "@/services/ruleStoreCache";
import { useSettingsStore } from "@/stores/settingsStore";
import { useT } from "@/lib/i18n";
import { showToast } from "@/stores/toastStore";
import { formatBytes, formatCount } from "@/lib/format";
import { Button } from "@/components/Button";
import { Hint } from "@/components/Hint";
import { Drawer } from "@/components/Drawer";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { ToolPageShell } from "@/components/ToolPageShell";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { UnderlineTabs } from "@/components/UnderlineTabs";
import { Select, Switch, TextField } from "@/components/controls";
import { Modal } from "@/components/Modal";

type StoreTab = "builtin" | "remote";
type RuleTab = "all" | "builtin" | "pack";
type RuleDraft = {
  id: string;
  name: string;
  impact: string;
  category: string;
  risk: string;
  paths: string;
};

type CustomRuleDraft = {
  name: string;
  impact: string;
  category: string;
  risk: string;
  mode: string;
  paths: string;
};

/** 规则表单字段标签：字段旁 ? 悬浮说明，统一走 Radix Tooltip。 */
function RuleFieldLabel({ label, help }: { label: string; help: string }) {
  return (
    <span className="mb-1 flex items-center gap-1">
      <span className="text-2xs text-text-muted">{label}</span>
      <Hint content={help} side="top">
        <span
          role="img"
          tabIndex={0}
          aria-label={`${label}说明`}
          className="focus-ring inline-flex h-3.5 w-3.5 items-center justify-center rounded-full text-text-muted transition-colors hover:text-text"
        >
          <CircleHelp size={12} aria-hidden="true" />
        </span>
      </Hint>
    </span>
  );
}

const emptyCustomRuleDraft: CustomRuleDraft = {
  name: "",
  impact: "",
  category: "other",
  risk: "safe",
  mode: "contents",
  paths: "",
};

function draftFrom(rule: RuleInfo): RuleDraft {
  return {
    id: rule.id,
    name: rule.name,
    impact: rule.impact,
    category: rule.category,
    risk: rule.risk,
    paths: rule.paths.join("\n"),
  };
}

/** 规则商店：内置规则浏览/编辑；远程商店为后续扩展位。 */
/**
 * 远程包列表骨架：排版与真实行一致（图标 + 标题行 + 说明行），
 * 清单到达后版面不跳变。首次加载与刷新时都显示，替代空白「加载中…」。
 */
function StoreListSkeleton() {
  return (
    <div aria-busy="true" role="status">
      {Array.from({ length: 4 }, (_, index) => (
        <div key={index} className="flex w-full items-start gap-3 border-b border-border px-4 py-3 last:border-b-0">
          <span className="min-w-0 flex-1">
            <span className="flex flex-wrap items-center gap-2">
              <span className="h-4 w-32 animate-pulse rounded bg-surface-2" />
              <span className="h-3.5 w-10 animate-pulse rounded bg-surface-2" />
            </span>
            <span className="mt-1.5 block h-3 w-3/4 animate-pulse rounded bg-surface-2" />
            <span className="mt-1 block h-3 w-1/3 animate-pulse rounded bg-surface-2" />
          </span>
          <span className="h-7 w-16 shrink-0 animate-pulse rounded-md bg-surface-2" />
        </div>
      ))}
    </div>
  );
}

export function RuleStoreView() {
  const t = useT();
  const settings = useSettingsStore((s) => s.settings);
  const [rules, setRules] = useState<RuleInfo[] | null>(null);
  const [stats, setStats] = useState<RuleStatsReport | null>(null);
  const [error, setError] = useState("");
  const [storeTab, setStoreTab] = useState<StoreTab>("builtin");
  const [customPageOpen, setCustomPageOpen] = useState(false);
  const [tab, setTab] = useState<RuleTab>("all");
  const [category, setCategory] = useState("all");
  const [query, setQuery] = useState("");
  const [pageSize, setPageSize] = useState(20);
  const [page, setPage] = useState(1);
  const [statsOpen, setStatsOpen] = useState(false);
  const [remotePacks, setRemotePacks] = useState<RemotePackInfo[] | null>(null);
  const [remoteError, setRemoteError] = useState("");
  const [remoteBusy, setRemoteBusy] = useState("");
  const [remoteDetail, setRemoteDetail] = useState<RemotePackInfo | null>(null);
  const [uninstallConfirm, setUninstallConfirm] = useState<RemotePackInfo | null>(null);
  const [storeUrlOpen, setStoreUrlOpen] = useState(false);
  const [storeUrlDraft, setStoreUrlDraft] = useState("");
  const [storeStatus, setStoreStatus] = useState<RuleStoreStatus | null>(null);
  const [preview, setPreview] = useState<RulePackPreview | null>(null);
  const [detailId, setDetailId] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState<RuleDraft | null>(null);
  const [createOpen, setCreateOpen] = useState(false);
  const [createDraft, setCreateDraft] = useState<CustomRuleDraft>(emptyCustomRuleDraft);
  const [createBusy, setCreateBusy] = useState(false);

  const load = useCallback(async () => {
    setError("");
    try {
      const [list, report] = await Promise.all([fetchRules(), fetchRuleStats()]);
      setRules(list);
      setStats(report);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const loadRemote = useCallback(async (refresh = false) => {
    setRemoteError("");
    // 先同步渲染磁盘缓存里的清单（如果有），避免切标签先看到一整块「加载中」。
    setRemotePacks((current) => current ?? peekRemotePacks());
    setStoreStatus((current) => current ?? peekStoreStatus());
    try {
      const [packs, status] = await Promise.all([loadRemotePacks(refresh), loadStoreStatus()]);
      setRemotePacks(packs);
      setStoreStatus(status);
    } catch (e) {
      setRemoteError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  // 后台刷新完成（或写操作失效缓存后）同步到视图。
  useEffect(() => subscribeRuleStoreCache(() => {
    const cached = peekRemotePacks();
    if (cached) setRemotePacks(cached);
  }), []);

  useEffect(() => {
    if (storeTab === "remote") void loadRemote();
  }, [storeTab, loadRemote]);

  useEffect(() => {
    setPage(1);
  }, [customPageOpen, tab, category, query, pageSize]);

  const customRules = useMemo(() => (rules ?? []).filter((r) => r.source === "custom"), [rules]);
  const scopedRules = customPageOpen ? customRules : (rules ?? []);
  const categories = useMemo(
    () => Array.from(new Set(scopedRules.map((r) => r.category))).sort(),
    [scopedRules],
  );
  const builtinCount = rules?.filter((r) => r.source === "builtin").length ?? 0;
  const customCount = customRules.length;
  const enabledCustomCount = customRules.filter((r) => !settings.ignoredRuleIds.includes(r.id)).length;
  const packCount = rules?.filter((r) => r.source === "pack").length ?? 0;
  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return scopedRules.filter((r) => {
      if (!customPageOpen && tab !== "all" && r.source !== tab) return false;
      if (category !== "all" && r.category !== category) return false;
      if (!q) return true;
      return `${r.name} ${r.id} ${r.category} ${r.impact}`.toLowerCase().includes(q);
    });
  }, [scopedRules, customPageOpen, tab, category, query]);

  const totalPages = Math.max(1, Math.ceil(filtered.length / pageSize));
  const currentPage = Math.min(page, totalPages);
  const paged = filtered.slice((currentPage - 1) * pageSize, currentPage * pageSize);
  const statsById = new Map((stats?.rules ?? []).map((s) => [s.ruleId, s]));
  const rankedStats = [...(stats?.rules ?? [])]
    .filter((s) => s.hits > 0)
    .sort((a, b) => b.lastBytes - a.lastBytes || b.hits - a.hits);
  const detail = rules?.find((r) => r.id === detailId) ?? null;
  const detailStat = detail ? statsById.get(detail.id) : undefined;
  const canEdit = !!detail && detail.source === "builtin" && settings.allowBuiltinRuleEdit;

  const riskOptions = [
    { value: "protected", label: t("保护") },
    { value: "sensitive", label: t("敏感") },
    { value: "regret", label: t("后悔") },
    { value: "confirm", label: t("确认") },
    { value: "safe", label: t("安全") },
    { value: "unknown", label: t("未知") },
    { value: "measure_only", label: t("仅测量") },
  ];
  const riskLabel = (value: string) =>
    riskOptions.find((o) => o.value === value)?.label ?? value;

  const openDetail = (rule: RuleInfo) => {
    setDetailId(rule.id);
    setDraft(draftFrom(rule));
    setEditing(false);
  };

  const saveEdit = async () => {
    if (!draft) return;
    const msg = await saveBuiltinRuleEdit({
      ...draft,
      paths: draft.paths.split(/\r?\n/).map((p) => p.trim()).filter(Boolean),
    });
    if (msg) {
      showToast(msg, "error");
      return;
    }
    showToast(t("规则修改已保存"));
    setEditing(false);
    await load();
  };

  const resetEdit = async () => {
    if (!draft) return;
    const msg = await resetBuiltinRuleEdit(draft.id);
    if (msg) {
      showToast(msg, "error");
      return;
    }
    showToast(t("已恢复内置规则"));
    setEditing(false);
    await load();
  };

  const openCustomPage = () => {
    setCustomPageOpen(true);
    setCategory("all");
    setQuery("");
    setPage(1);
  };

  const closeCustomPage = () => {
    setCustomPageOpen(false);
    setCategory("all");
    setQuery("");
    setPage(1);
  };

  const saveCustomRule = async () => {
    if (!createDraft.name.trim()) {
      showToast(t("规则名称不能为空"), "error");
      return;
    }
    const paths = createDraft.paths.split(/\r?\n/).map((p) => p.trim()).filter(Boolean);
    if (paths.length === 0) {
      showToast(t("请至少填写一条路径"), "error");
      return;
    }
    setCreateBusy(true);
    try {
      const msg = await createCustomRule({
        name: createDraft.name.trim(),
        impact: createDraft.impact.trim(),
        category: createDraft.category.trim() || "other",
        risk: createDraft.risk,
        mode: createDraft.mode,
        paths,
      });
      if (msg) {
        showToast(msg, "error");
        return;
      }
      showToast(t("自定义规则已添加"));
      setCreateOpen(false);
      setCreateDraft(emptyCustomRuleDraft);
      await load();
    } finally {
      setCreateBusy(false);
    }
  };

  /** 行内开关：切换规则是否参与扫描（写/删 ignoredRuleIds，与原设置页同一字段）。 */
  const toggleRuleIgnored = (id: string, ignored: boolean) => {
    const next = ignored
      ? settings.ignoredRuleIds.filter((x) => x !== id)
      : [...settings.ignoredRuleIds, id];
    useSettingsStore.getState().update("ignoredRuleIds", next);
  };

  const runPackAction = async (id: string, action: () => Promise<string>, ok: string) => {
    setRemoteBusy(id);
    try {
      const msg = await action();
      if (msg) showToast(msg, "error");
      else {
        showToast(t(ok));
        setRemoteDetail(null);
        setUninstallConfirm(null);
        // 安装状态已变，缓存里的 installed/enabled 字段全部作废。
        invalidateRuleStoreCache();
        await loadRemote(true);
        await load();
      }
    } finally {
      setRemoteBusy("");
    }
  };

  /** 安装/更新前先下载解析：把「会清理哪些目录、本机现在多大」摆给用户。 */
  const openPackPreview = async (pack: RemotePackInfo) => {
    setRemoteBusy(pack.id);
    try {
      const result = await previewRulePack(pack.id);
      setPreview(result);
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setRemoteBusy("");
    }
  };

  const confirmInstall = async () => {
    const pack = preview?.pack;
    if (!pack) return;
    setPreview(null);
    await runPackAction(pack.id, () => downloadRulePack(pack.id), pack.installed ? "规则包已更新" : "规则包已安装");
  };

  const importPack = async () => {
    const path = await chooseRulePackFile();
    if (!path) return;
    const msg = await importLocalRulePack(path);
    if (msg) showToast(msg, "error");
    else {
      showToast(t("规则包已导入"));
      await loadRemote(true);
      await load();
    }
  };

  return (
    <ToolPageShell
      title={customPageOpen ? t("自定义规则") : t("规则商店")}
      subtitle={customPageOpen ? t("管理仅在本机生效的清理规则。") : t("浏览内置规则、本机自定义规则与远程规则包；远程包只含路径，不执行命令。")}
      actions={
        customPageOpen ? (
          <>
            <Button size="sm" icon={RefreshCw} onClick={() => void load()}>{t("刷新")}</Button>
            <Button
              size="sm"
              variant="primary"
              icon={Plus}
              onClick={() => { setCreateDraft(emptyCustomRuleDraft); setCreateOpen(true); }}
            >
              {t("新增规则")}
            </Button>
          </>
        ) : (
          <Button size="sm" icon={RefreshCw} onClick={() => (storeTab === "remote" ? void loadRemote(true) : void load())}>
            {t("刷新")}
          </Button>
        )
      }
      toolbar={
        customPageOpen ? (
          <div className="flex w-full flex-wrap items-center gap-3">
            <Button variant="ghost" size="sm" icon={ChevronLeft} onClick={closeCustomPage}>
              {t("规则商店")}
            </Button>
            <span className="h-4 w-px bg-border" aria-hidden="true" />
            <span className="text-xs text-text-muted">
              {t("共 {total} 条 · 已启用 {enabled} 条", { total: customCount, enabled: enabledCustomCount })}
            </span>
            <div className="ml-auto flex flex-wrap items-center gap-2">
              <Select
                value={category}
                onChange={setCategory}
                options={[
                  { value: "all", label: t("全部分类") },
                  ...categories.map((c) => ({ value: c, label: c })),
                ]}
                label={t("按分类筛选")}
              />
              <TextField
                value={query}
                onChange={setQuery}
                label={t("搜索规则")}
                placeholder={t("名称 / ID / 分类")}
                className="w-48"
              />
            </div>
          </div>
        ) : (
          <UnderlineTabs
            label={t("规则商店分类")}
            value={storeTab}
            onChange={(key) => { setStoreTab(key as StoreTab); closeCustomPage(); }}
            items={[
              { key: "builtin", label: t("内置") },
              { key: "remote", label: t("远程商店") },
            ]}
          />
        )
      }
      divided={false}
      footer={<>
        <div className="flex min-w-0 items-center gap-3">
          <span className="text-xs text-text-muted">
            {customPageOpen
              ? t("共 {total} 条自定义规则 · 当前显示 {shown} 条", { total: customCount, shown: filtered.length })
              : storeTab === "remote"
                ? t("{n} 个规则包 · 已安装 {installed} 个", { n: remotePacks?.length ?? 0, installed: remotePacks?.filter((p) => p.installed).length ?? 0 })
                : t("共 {total} 条规则 · 当前显示 {shown} 条", { total: rules?.length ?? 0, shown: filtered.length })}
          </span>
          {storeTab === "remote" && (
            <span className="hidden text-xs text-text-muted sm:inline">
              {t("远程规则只含路径与引导，不会自动执行命令。")}
            </span>
          )}
        </div>
        <div className="flex items-center gap-3">
          {(customPageOpen || storeTab === "builtin") && filtered.length > 0 && (
            <div className="flex items-center gap-2 text-xs text-text-muted">
              <label className="flex items-center gap-2">
                {t("每页")}
                <Select
                  value={String(pageSize)}
                  onChange={(v) => setPageSize(Number(v))}
                  options={[10, 20, 50, 100].map((n) => ({ value: String(n), label: String(n) }))}
                  label={t("每页显示数量")}
                />
                {t("条")}
              </label>
              <div className="flex items-center gap-2">
                <span className="tabular-nums">{(currentPage - 1) * pageSize + 1}-{Math.min(currentPage * pageSize, filtered.length)} / {filtered.length}</span>
                <Button variant="ghost" size="sm" icon={ChevronLeft} disabled={currentPage <= 1} onClick={() => setPage(currentPage - 1)} aria-label={t("上一页")} />
                <span className="tabular-nums">{currentPage} / {totalPages}</span>
                <Button variant="ghost" size="sm" icon={ChevronRight} disabled={currentPage >= totalPages} onClick={() => setPage(currentPage + 1)} aria-label={t("下一页")} />
              </div>
            </div>
          )}
          <div className="flex items-center gap-2">
            <Button size="sm" icon={ScrollText} onClick={() => setStatsOpen(true)}>{t("规则命中率")}</Button>
          </div>
        </div>
      </>}
    >
      {storeTab === "builtin" ? (
        <>
          {!customPageOpen && (
            <div className="mb-5 grid gap-4 lg:grid-cols-[1.6fr_1fr]">
              <section className="card overflow-hidden rounded-xl border border-border">
                <div className="flex items-start gap-3 p-4">
                  <span className="flex size-10 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent">
                    <ScrollText size={19} aria-hidden="true" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <h2 className="text-sm font-semibold">{t("自定义规则")}</h2>
                    <p className="mt-1 text-xs leading-relaxed text-text-muted">
                      {t("为个人目录创建清理规则，仅在本机生效。")}
                    </p>
                  </div>
                  <Button
                    size="sm"
                    variant="primary"
                    icon={Plus}
                    onClick={() => { setCreateDraft(emptyCustomRuleDraft); setCreateOpen(true); }}
                  >
                    {t("新增规则")}
                  </Button>
                </div>
                <div className="flex items-center justify-between gap-3 border-t border-border bg-surface-2/30 px-4 py-2.5">
                  <span className="text-xs text-text-muted">
                    {t("共 {total} 条 · 已启用 {enabled} 条", { total: customCount, enabled: enabledCustomCount })}
                  </span>
                  <Button variant="ghost" size="sm" onClick={openCustomPage}>
                    {t("管理规则")}
                    <ChevronRight size={14} aria-hidden="true" />
                  </Button>
                </div>
              </section>

              <button
                type="button"
                onClick={() => setStatsOpen(true)}
                aria-label={`${t("规则命中率")} · ${t("查看详情")}`}
                className="focus-ring interactive card flex h-full flex-col items-stretch gap-3 rounded-xl border border-border px-4 py-3 text-left hover:bg-surface-2/40"
              >
                <span className="flex items-center gap-2 text-sm font-medium">
                  <ScrollText size={16} className="shrink-0 text-accent" />
                  {t("规则命中率")}
                </span>
                <span className="min-w-0 flex-1 text-xs text-text-muted">
                  {t("基于 {n} 次 GUI 扫描的本地累计统计", { n: formatCount(stats?.totalScans ?? 0) })}
                </span>
                <span className="flex items-center gap-1 text-xs text-text-secondary">
                  {t("查看详情")}
                  <ChevronRight size={14} className="text-text-muted" aria-hidden="true" />
                </span>
              </button>
            </div>
          )}

          {/* 筛选栏滚动到顶后固定：sticky 依赖滚动容器，外层 section 不能用 overflow-hidden 裁剪 */}
          <section className="card rounded-xl border border-border [&>*:last-child]:rounded-b-xl">
            {!customPageOpen && (
              <div className="sticky top-0 z-10 flex flex-wrap items-center justify-between gap-3 rounded-t-xl border-b border-border bg-surface px-4 py-2.5">
                <UnderlineTabs
                  label={t("规则来源")}
                  value={tab}
                  onChange={(key) => setTab(key as RuleTab)}
                  items={[
                    { key: "all", label: `${t("全部")} ${rules?.length ?? 0}` },
                    { key: "builtin", label: `${t("内置")} ${builtinCount}` },
                    { key: "pack", label: `${t("远程包")} ${packCount}` },
                  ]}
                />
                <div className="flex flex-wrap items-center gap-2">
                  <Select
                    value={category}
                    onChange={setCategory}
                    options={[
                      { value: "all", label: t("全部分类") },
                      ...categories.map((c) => ({ value: c, label: c })),
                    ]}
                    label={t("按分类筛选")}
                  />
                  <TextField
                    value={query}
                    onChange={setQuery}
                    label={t("搜索规则")}
                    placeholder={t("名称 / ID / 分类")}
                    className="w-48"
                  />
                </div>
              </div>
            )}

            {error && <div className="px-4 py-3 text-xs text-destructive">{t("加载失败")}：{error}</div>}
            {!error && rules === null && <StoreListSkeleton />}
            {!error && rules !== null && paged.length === 0 && (
              customPageOpen && customCount === 0 ? (
                <ToolEmptyState
                  kind="tool"
                  title={t("还没有自定义规则")}
                  description={t("为常用缓存目录添加一条规则，之后即可在扫描中重复使用。")}
                  action={
                    <Button
                      variant="primary"
                      icon={Plus}
                      onClick={() => { setCreateDraft(emptyCustomRuleDraft); setCreateOpen(true); }}
                    >
                      {t("新增规则")}
                    </Button>
                  }
                />
              ) : (
                <div className="px-4 py-10 text-center text-sm text-text-muted">{t("没有匹配的规则")}</div>
              )
            )}

            {paged.map((r) => {
              const ignored = settings.ignoredRuleIds.includes(r.id);
              return (
                <div
                  key={r.id}
                  className="flex w-full items-center gap-3 border-b border-border px-4 py-3 transition-colors last:border-b-0 hover:bg-surface-2/40"
                >
                  <button
                    type="button"
                    onClick={() => openDetail(r)}
                    aria-label={`${t("查看详情")} ${r.name}`}
                    className="focus-ring interactive flex min-w-0 flex-1 items-start gap-3 text-left"
                  >
                    <span className="min-w-0 flex-1">
                      <span className="flex flex-wrap items-center gap-2">
                        <span className="truncate text-sm font-medium">{r.name}</span>
                        {ignored && (
                          <span className="shrink-0 rounded bg-surface-2 px-1.5 py-0.5 text-2xs text-text-muted">{t("已忽略")}</span>
                        )}
                        <span className="shrink-0 rounded bg-surface-2 px-1.5 py-0.5 text-2xs text-text-muted">
                          {r.source === "custom" ? t("自定义") : r.source === "pack" ? t("远程包") : t("内置")}
                          {r.modified ? ` · ${t("已修改")}` : ""}
                        </span>
                        <span className="shrink-0 rounded bg-surface-2 px-1.5 py-0.5 text-2xs text-text-muted">{r.category}</span>
                      </span>
                      <span className="mt-1 block truncate text-xs text-text-secondary">
                        {r.impact || t("暂无简介")}
                      </span>
                    </span>
                  </button>
                  <Switch
                    checked={!ignored}
                    onChange={() => toggleRuleIgnored(r.id, ignored)}
                    label={`${r.name} ${t("参与扫描")}`}
                  />
                </div>
              );
            })}

          </section>
        </>
      ) : (
        <section className="card overflow-hidden rounded-xl border border-border">
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-2.5">
            <div className="flex items-center gap-2 text-sm font-medium">
              <Store size={15} className="text-accent" />
              {t("远程商店")}
              <span className="text-2xs text-text-muted">{remotePacks?.length ?? 0}</span>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Button
                size="sm"
                icon={Link2}
                onClick={() => { setStoreUrlDraft(settings.ruleStoreURL); setStoreUrlOpen(true); }}
              >
                {t("清单地址")}
              </Button>
              {storeStatus?.custom && (
                <Button
                  size="sm"
                  icon={RotateCcw}
                  onClick={() => {
                    void (async () => {
                      await useSettingsStore.getState().update("ruleStoreURL", "");
                      showToast(t("已恢复官方规则商店"));
                      await loadRemote(true);
                    })();
                  }}
                >
                  {t("恢复官方源")}
                </Button>
              )}
              <Button size="sm" icon={Upload} onClick={() => void importPack()}>{t("导入本地包")}</Button>
              <Button size="sm" icon={RefreshCw} onClick={() => void loadRemote(true)}>{t("刷新")}</Button>
            </div>
          </div>
          {storeStatus?.off ? (
            <p className="border-b border-border bg-surface-2/40 px-4 py-2.5 text-xs text-text-muted">
              {t("远程商店已关闭，当前只使用内置规则与本地导入的规则包。在「清单地址」中清空即可恢复官方源。")}
            </p>
          ) : (
            <p className="border-b border-border bg-surface-2/40 px-4 py-2.5 text-xs text-text-muted">
              {storeStatus?.custom ? t("当前使用自定义清单地址：") : t("官方规则商店：")}
              <span className="break-all font-mono text-2xs">{storeStatus?.url || "…"}</span>
              {storeStatus?.signatureEnforced ? ` · ${t("清单签名校验已开启")}` : ""}
            </p>
          )}
          {remoteError && <div className="px-4 py-3 text-xs text-destructive">{t("加载失败")}：{remoteError}</div>}
          {!remoteError && remotePacks === null && <StoreListSkeleton />}
          {!remoteError && remotePacks?.length === 0 && (
            <ToolEmptyState
              kind="tool"
              title={t("暂无远程规则包")}
              description={
                storeStatus?.off
                  ? t("远程商店已关闭。导入本地规则包，或在「清单地址」中设置一个地址再刷新。")
                  : t("清单里还没有规则包，可刷新重试，或先导入本地规则包。")
              }
              action={
                <div className="flex flex-wrap items-center justify-center gap-2">
                  <Button variant="primary" icon={RefreshCw} onClick={() => void loadRemote(true)}>
                    {t("刷新")}
                  </Button>
                  <Button variant="secondary" icon={Upload} onClick={() => void importPack()}>{t("导入本地包")}</Button>
                </div>
              }
            />
          )}
          {remotePacks?.map((p) => (
            <button
              key={p.id}
              type="button"
              onClick={() => setRemoteDetail(p)}
              className="focus-ring interactive flex w-full items-start gap-3 border-b border-border px-4 py-3 text-left last:border-b-0 hover:bg-surface-2/40"
            >
              <span className="min-w-0 flex-1">
                <span className="flex flex-wrap items-center gap-2">
                  <span className="truncate text-sm font-medium">{p.name}</span>
                  <code className="shrink-0 rounded bg-surface-2 px-1.5 py-0.5 font-mono text-2xs text-text-muted">v{p.version}</code>
                  {p.verified ? (
                    <span className="inline-flex shrink-0 items-center gap-1 rounded bg-accent-soft px-1.5 py-0.5 text-2xs text-accent">
                      <BadgeCheck size={11} aria-hidden="true" />{t("官方")}
                    </span>
                  ) : (
                    <span className="shrink-0 rounded bg-surface-2 px-1.5 py-0.5 text-2xs text-text-muted">{t("第三方")}</span>
                  )}
                  {p.installed && (
                    <span className="shrink-0 rounded bg-accent-soft px-1.5 py-0.5 text-2xs text-accent">
                      {p.enabled ? t("已安装") : t("已停用")}
                    </span>
                  )}
                  {p.updateAvailable && (
                    <span className="shrink-0 rounded bg-surface-2 px-1.5 py-0.5 text-2xs text-accent">{t("有更新")}</span>
                  )}
                  {p.revoked && (
                    <span className="shrink-0 rounded bg-surface-2 px-1.5 py-0.5 text-2xs text-destructive">{t("已撤回")}</span>
                  )}
                  {p.blocked && (
                    <Hint content={p.blocked}>
                      <span className="shrink-0 rounded bg-surface-2 px-1.5 py-0.5 text-2xs text-text-muted">
                        {t("不可安装")}
                      </span>
                    </Hint>
                  )}
                </span>
                <span className="mt-1 block truncate text-xs text-text-secondary">{p.description}</span>
                <span className="mt-1 block text-2xs text-text-muted">
                  {p.author ? `${p.author} · ` : ""}{p.ruleCount} {t("条规则")}
                </span>
              </span>
              <ChevronRight size={15} className="mt-1 shrink-0 text-text-muted" aria-hidden="true" />
            </button>
          ))}
        </section>
      )}

      <Modal
        open={createOpen}
        onClose={() => { if (!createBusy) setCreateOpen(false); }}
        label={t("新增自定义规则")}
        width={560}
        dismissible={!createBusy}
      >
        <div className="space-y-4">
          <div>
            <h2 className="text-sm font-semibold">{t("新增自定义规则")}</h2>
            <p className="mt-1 text-xs text-text-muted">
              {t("为个人目录创建清理规则，仅在本机生效。")}
            </p>
          </div>

          <label className="block">
            <RuleFieldLabel label={t("名称")} help={t("规则显示名称，仅用于识别；建议简短，如「Safari 缓存」。")} />
            <TextField
              value={createDraft.name}
              onChange={(v) => setCreateDraft({ ...createDraft, name: v })}
              label={t("名称")}
              className="w-full"
            />
          </label>
          <label className="block">
            <RuleFieldLabel label={t("简介")} help={t("简要说明清理内容与影响，会显示在规则列表和确认页。")} />
            <TextField
              value={createDraft.impact}
              onChange={(v) => setCreateDraft({ ...createDraft, impact: v })}
              label={t("简介")}
              className="w-full"
            />
          </label>
          <div className="flex gap-3">
            <label className="min-w-0 flex-1">
              <RuleFieldLabel label={t("分类")} help={t("用于规则列表分组筛选，可填写自定义分类，如 Browser、Dev。")} />
              <TextField
                value={createDraft.category}
                onChange={(v) => setCreateDraft({ ...createDraft, category: v })}
                label={t("分类")}
                className="w-full"
              />
            </label>
            <label className="min-w-0 flex-1">
              <RuleFieldLabel label={t("风险")} help={t("决定默认是否勾选与二次确认：「安全」默认勾选；「仅测量」需二次确认；「保护」「未知」不可清理。")} />
              <Select
                value={createDraft.risk}
                onChange={(v) => setCreateDraft({ ...createDraft, risk: v })}
                options={riskOptions}
                label={t("风险")}
              />
            </label>
          </div>
          <label className="block">
            <RuleFieldLabel label={t("清理方式")} help={t("「清空内容」保留目录本身；「删除整个目录」连目录一起移除；「通配符匹配」按路径中的 * ? ** 匹配文件。")} />
            <Select
              value={createDraft.mode}
              onChange={(v) => setCreateDraft({ ...createDraft, mode: v })}
              options={[
                { value: "contents", label: t("清空内容（保留目录）") },
                { value: "whole", label: t("删除整个目录") },
                { value: "glob", label: t("通配符匹配") },
              ]}
              label={t("清理方式")}
            />
          </label>
          <label className="block">
            <RuleFieldLabel label={t("路径（每行一条）")} help={t("每行一条，支持 ~ 代表家目录；空行自动忽略。通配符需配合「通配符匹配」模式，如 ~/Library/Caches/**/*.log。")} />
            <textarea
              aria-label={t("路径（每行一条）")}
              value={createDraft.paths}
              onChange={(e) => setCreateDraft({ ...createDraft, paths: e.target.value })}
              rows={5}
              placeholder={"~/Library/Caches/Example"}
              className="focus-ring interactive w-full resize-y rounded-lg border border-border bg-surface px-3 py-2 font-mono text-2xs text-text shadow-sm"
            />
          </label>
          <div className="flex justify-end gap-2">
            <Button size="sm" disabled={createBusy} onClick={() => setCreateOpen(false)}>{t("取消")}</Button>
            <Button size="sm" variant="primary" icon={Save} spinning={createBusy} disabled={createBusy} onClick={() => void saveCustomRule()}>
              {t("保存")}
            </Button>
          </div>
        </div>
      </Modal>

      <Modal
        open={statsOpen}
        onClose={() => setStatsOpen(false)}
        label={t("规则命中率")}
        width={520}
      >
        <div className="space-y-4">
          <h2 className="text-sm font-semibold">{t("规则命中率")}</h2>
          <p className="text-xs leading-relaxed text-text-secondary">
            {t("基于 {n} 次 GUI 扫描的本地累计统计。命中 = 规则实际量到内容，不受临时尺寸筛选影响；CLI / MCP 的临时扫描不计入分母。", { n: formatCount(stats?.totalScans ?? 0) })}
          </p>
          {rankedStats.length > 0 ? (
            <div className="space-y-2">
              {rankedStats.map((s) => (
                <div key={s.ruleId} className="flex items-center gap-3 text-xs">
                  <span className="min-w-0 flex-1 truncate text-text-secondary">
                    {s.name || s.ruleId}
                  </span>
                  <span className="shrink-0 tabular-nums text-text-muted">
                    {s.hits}/{s.scans} · {Math.round(s.hitRate * 100)}%
                  </span>
                  <span className="w-20 shrink-0 text-right tabular-nums text-text-secondary">
                    {formatBytes(s.lastBytes)}
                  </span>
                </div>
              ))}
            </div>
          ) : (
            <p className="text-xs text-text-muted">{t("还没有可统计的扫描命中，先运行一次扫描。")}</p>
          )}
        </div>
      </Modal>

      <Modal
        open={storeUrlOpen}
        onClose={() => setStoreUrlOpen(false)}
        label={t("设置规则清单地址")}
        width={520}
      >
        <div className="space-y-4">
          <h2 className="text-sm font-semibold">{t("设置规则清单地址")}</h2>
          <TextField
            value={storeUrlDraft}
            onChange={setStoreUrlDraft}
            label={t("规则清单地址")}
            placeholder="https://example.com/rules/registry.json"
            className="w-full"
          />
          <p className="text-xs text-text-muted">
            {t("填入 registry.json 的地址（必须是 HTTPS，本机地址除外）；留空使用官方源，填 off 关闭远程商店。")}
          </p>
          <button
            type="button"
            className="focus-ring text-2xs text-accent hover:underline"
            onClick={() => setStoreUrlDraft(storeStatus?.defaultUrl || "")}
          >
            {t("填入官方地址")}
          </button>
          <div className="flex justify-end gap-2">
            <Button size="sm" onClick={() => setStoreUrlOpen(false)}>{t("取消")}</Button>
            <Button
              size="sm"
              variant="primary"
              icon={Save}
              onClick={() => {
                // 先确认设置写入完成再刷新，否则后端会读到旧地址。
                void (async () => {
                  await useSettingsStore.getState().update("ruleStoreURL", storeUrlDraft.trim());
                  setStoreUrlOpen(false);
                  showToast(t("规则清单地址已保存"));
                  await loadRemote(true);
                })();
              }}
            >
              {t("保存")}
            </Button>
          </div>
        </div>
      </Modal>

      <Drawer
        open={detail !== null}
        onClose={() => { setDetailId(null); setEditing(false); }}
        title={
          detail ? (
            <BreadcrumbBack parent={t("nav.rulestore")} current={detail.name} onBack={() => { setDetailId(null); setEditing(false); }} size={12} />
          ) : t("规则详情")
        }
      >        {detail && (
          <div className="space-y-5">
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-base font-semibold">{detail.name}</h2>
                <span className="rounded bg-surface-2 px-1.5 py-0.5 text-2xs text-text-muted">
                  {detail.source === "custom" ? t("自定义") : detail.source === "pack" ? t("远程包") : t("内置")}
                  {detail.modified ? ` · ${t("已修改")}` : ""}
                </span>
              </div>
              <p className="mt-2 text-xs leading-relaxed text-text-secondary">
                {detail.impact || t("暂无简介")}
              </p>
              {detail.impactWarning && (
                <p className="mt-2 rounded-lg bg-destructive-soft px-3 py-2 text-xs text-destructive">
                  ⚠ {detail.impactWarning}
                </p>
              )}
            </div>

            <div>
              <h3 className="mb-2 text-xs font-medium text-text-muted">{t("基本信息")}</h3>
              <dl className="space-y-2 text-xs">
                <div className="flex justify-between gap-3"><dt className="text-text-muted">ID</dt><dd className="break-all text-right font-mono text-text-secondary">{detail.id}</dd></div>
                <div className="flex items-center justify-between gap-3">
                  <dt className="text-text-muted">{t("参与扫描")}</dt>
                  <dd>
                    <Switch
                      checked={!settings.ignoredRuleIds.includes(detail.id)}
                      onChange={() => toggleRuleIgnored(detail.id, settings.ignoredRuleIds.includes(detail.id))}
                      label={`${detail.name} ${t("参与扫描")}`}
                    />
                  </dd>
                </div>
                <div className="flex justify-between gap-3"><dt className="text-text-muted">{t("分类")}</dt><dd className="text-text-secondary">{detail.category}</dd></div>
                <div className="flex justify-between gap-3"><dt className="text-text-muted">{t("风险")}</dt><dd className="text-text-secondary">{riskLabel(detail.risk)}</dd></div>
                <div className="flex justify-between gap-3"><dt className="text-text-muted">{t("命中")}</dt><dd className="text-text-secondary">{detailStat ? `${detailStat.hits}/${detailStat.scans} · ${Math.round(detailStat.hitRate * 100)}% · ${formatBytes(detailStat.lastBytes)}` : t("暂无统计")}</dd></div>
              </dl>
            </div>

            <div>
              <h3 className="mb-2 text-xs font-medium text-text-muted">{t("路径范围")}</h3>
              {detail.paths.length > 0 ? (
                <div className="space-y-1.5">
                  {detail.paths.map((p) => (
                    <code key={p} className="block break-all rounded bg-surface-2 px-2.5 py-2 font-mono text-2xs text-text-secondary">{p}</code>
                  ))}
                </div>
              ) : (
                <p className="text-xs text-text-muted">{t("该规则没有路径范围")}</p>
              )}
            </div>

            {detail.guide.length > 0 && (
              <div>
                <h3 className="mb-2 text-xs font-medium text-text-muted">{t("官方命令")}</h3>
                <div className="space-y-1.5">
                  {detail.guide.map((g) => (
                    <code key={g} className="block break-all rounded bg-surface-2 px-2.5 py-2 font-mono text-2xs text-text-secondary">{g}</code>
                  ))}
                </div>
              </div>
            )}

            {detail.noPathDelete && (
              <p className="rounded-lg bg-surface-2 px-3 py-2 text-xs text-text-secondary">
                {t("该规则禁止按路径删除，仅提供官方命令引导。")}
              </p>
            )}

            {detail.source === "builtin" && (
              <div className="border-t border-border pt-4">
                <div className="flex items-center justify-between gap-3">
                  <h3 className="text-xs font-medium text-text-muted">{t("内置规则编辑")}</h3>
                  {canEdit && !editing && (
                    <Button size="sm" icon={Pencil} onClick={() => setEditing(true)}>{t("编辑")}</Button>
                  )}
                </div>
                {!settings.allowBuiltinRuleEdit && (
                  <p className="mt-2 text-xs text-text-muted">
                    {t("在设置 → 高级中开启「允许修改内置规则」后可编辑常用字段。")}
                  </p>
                )}
                {settings.allowBuiltinRuleEdit && !editing && (
                  <p className="mt-2 text-xs text-text-muted">
                    {detail.modified
                      ? t("当前使用本地覆盖；点击下方按钮可恢复内置原样。")
                      : t("当前为内置原样。")}
                  </p>
                )}
                {canEdit && editing && draft && (
                  <div className="mt-3 space-y-3">
                    <label className="block">
                      <RuleFieldLabel label={t("名称")} help={t("规则显示名称，仅用于识别；建议简短，如「Safari 缓存」。")} />
                      <TextField value={draft.name} onChange={(v) => setDraft({ ...draft, name: v })} label={t("名称")} className="w-full" />
                    </label>
                    <label className="block">
                      <RuleFieldLabel label={t("简介")} help={t("简要说明清理内容与影响，会显示在规则列表和确认页。")} />
                      <TextField value={draft.impact} onChange={(v) => setDraft({ ...draft, impact: v })} label={t("简介")} className="w-full" />
                    </label>
                    <div className="flex gap-2">
                      <label className="min-w-0 flex-1">
                        <RuleFieldLabel label={t("分类")} help={t("用于规则列表分组筛选，可填写自定义分类，如 Browser、Dev。")} />
                        <Select
                          value={draft.category}
                          onChange={(v) => setDraft({ ...draft, category: v })}
                          options={Array.from(new Set([draft.category, ...categories])).map((c) => ({ value: c, label: c }))}
                          label={t("分类")}
                        />
                      </label>
                      <label className="min-w-0 flex-1">
                        <RuleFieldLabel label={t("风险")} help={t("决定默认是否勾选与二次确认：「安全」默认勾选；「仅测量」需二次确认；「保护」「未知」不可清理。")} />
                        <Select
                          value={draft.risk}
                          onChange={(v) => setDraft({ ...draft, risk: v })}
                          options={riskOptions}
                          label={t("风险")}
                        />
                      </label>
                    </div>
                    <label className="block">
                      <RuleFieldLabel label={t("路径（每行一条）")} help={t("每行一条，支持 ~ 代表家目录；空行自动忽略。通配符需配合「通配符匹配」模式，如 ~/Library/Caches/**/*.log。")} />
                      <textarea
                        aria-label={t("路径（每行一条）")}
                        value={draft.paths}
                        onChange={(e) => setDraft({ ...draft, paths: e.target.value })}
                        rows={5}
                        className="focus-ring interactive w-full resize-y rounded-lg border border-border bg-surface px-3 py-2 font-mono text-2xs text-text shadow-sm"
                      />
                    </label>
                    <div className="flex flex-wrap justify-end gap-2">
                      {detail.modified && (
                        <Button size="sm" icon={RotateCcw} onClick={() => void resetEdit()}>{t("恢复内置")}</Button>
                      )}
                      <Button size="sm" onClick={() => setEditing(false)}>{t("取消")}</Button>
                      <Button size="sm" variant="primary" icon={Save} onClick={() => void saveEdit()}>{t("保存")}</Button>
                    </div>
                  </div>
                )}
                {settings.allowBuiltinRuleEdit && !editing && detail.modified && (
                  <div className="mt-3 flex justify-end">
                    <Button size="sm" icon={RotateCcw} onClick={() => void resetEdit()}>{t("恢复内置")}</Button>
                  </div>
                )}
              </div>
            )}
          </div>
        )}
      </Drawer>

      <Drawer
        open={remoteDetail !== null}
        onClose={() => setRemoteDetail(null)}
        title={
          remoteDetail ? (
            <BreadcrumbBack parent={t("nav.rulestore")} current={remoteDetail.name} onBack={() => setRemoteDetail(null)} size={12} />
          ) : t("规则包详情")
        }
      >
        {remoteDetail && (
          <div className="space-y-5">
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-base font-semibold">{remoteDetail.name}</h2>
                <code className="rounded bg-surface-2 px-1.5 py-0.5 font-mono text-2xs text-text-muted">v{remoteDetail.version}</code>
              </div>
              <p className="mt-2 text-xs leading-relaxed text-text-secondary">
                {remoteDetail.description || t("暂无简介")}
              </p>
            </div>
            <dl className="space-y-2 text-xs">
              <div className="flex justify-between gap-3"><dt className="text-text-muted">ID</dt><dd className="break-all text-right font-mono text-text-secondary">{remoteDetail.id}</dd></div>
              <div className="flex justify-between gap-3"><dt className="text-text-muted">{t("作者")}</dt><dd className="text-text-secondary">{remoteDetail.author || "—"}</dd></div>
              <div className="flex justify-between gap-3"><dt className="text-text-muted">{t("来源")}</dt><dd className="text-text-secondary">{remoteDetail.verified ? t("CachePal 官方") : t("第三方")}</dd></div>
              <div className="flex justify-between gap-3"><dt className="text-text-muted">{t("规则数量")}</dt><dd className="text-text-secondary">{remoteDetail.ruleCount}</dd></div>
              {remoteDetail.platforms && (
                <div className="flex justify-between gap-3"><dt className="text-text-muted">{t("适用系统")}</dt><dd className="text-text-secondary">{remoteDetail.platforms.join(" / ")}</dd></div>
              )}
              <div className="flex justify-between gap-3"><dt className="text-text-muted">{t("本机状态")}</dt><dd className="text-text-secondary">
                {remoteDetail.installed ? `${t("已安装")} v${remoteDetail.installedVersion}${remoteDetail.enabled ? "" : ` · ${t("已停用")}`}` : t("未安装")}
                {remoteDetail.revoked ? ` · ${t("商店已撤回")}` : ""}
              </dd></div>
            </dl>
            {remoteDetail.tags && remoteDetail.tags.length > 0 && (
              <div className="flex flex-wrap gap-1.5">
                {remoteDetail.tags.map((tag) => (
                  <span key={tag} className="rounded bg-surface-2 px-1.5 py-0.5 text-2xs text-text-muted">#{tag}</span>
                ))}
              </div>
            )}
            {remoteDetail.blocked && (
              <p className="flex items-start gap-2 rounded-lg bg-surface-2 px-3 py-2 text-xs text-destructive">
                <ShieldAlert size={13} className="mt-0.5 shrink-0" aria-hidden="true" />
                {remoteDetail.blocked}
              </p>
            )}
            {remoteDetail.warnings && remoteDetail.warnings.length > 0 && (
              <ul className="space-y-1 rounded-lg bg-surface-2 px-3 py-2 text-xs text-text-secondary">
                {remoteDetail.warnings.map((w) => <li key={w}>· {w}</li>)}
              </ul>
            )}
            <p className="rounded-lg bg-surface-2 px-3 py-2 text-xs text-text-secondary">
              {t("远程规则只含路径与引导，禁止自动执行命令；覆盖内置规则需先在设置中开启「允许修改内置规则」。")}
            </p>
            <div className="flex flex-wrap justify-end gap-2 border-t border-border pt-4">
              {remoteDetail.installed && (
                <>
                  <Button size="sm" icon={RotateCcw} onClick={() => setUninstallConfirm(remoteDetail)}>{t("卸载")}</Button>
                  <Button size="sm" icon={Check} onClick={() => void runPackAction(remoteDetail.id, () => setRulePackEnabled(remoteDetail.id, !remoteDetail.enabled), remoteDetail.enabled ? "规则包已停用" : "规则包已启用")}>
                    {remoteDetail.enabled ? t("停用") : t("启用")}
                  </Button>
                </>
              )}
              {(!remoteDetail.installed || remoteDetail.updateAvailable) && (
                <Button
                  size="sm"
                  variant="primary"
                  icon={Download}
                  spinning={remoteBusy === remoteDetail.id}
                  disabled={!!remoteBusy || !!remoteDetail.blocked}
                  onClick={() => void openPackPreview(remoteDetail)}
                >
                  {remoteDetail.installed ? t("更新") : t("安装")}
                </Button>
              )}
            </div>
          </div>
        )}
      </Drawer>

      <Modal
        open={preview !== null}
        onClose={() => setPreview(null)}
        label={t("确认安装规则包")}
        width={620}
      >
        {preview && (
          <div className="space-y-4">
            <div>
              <h2 className="text-sm font-semibold">
                {preview.pack.installed ? t("更新") : t("安装")} {preview.manifest.name}
                <span className="ml-2 font-mono text-2xs font-normal text-text-muted">v{preview.manifest.version}</span>
              </h2>
              <p className="mt-1 text-xs text-text-muted">
                {t("下面是该规则包在本机会命中的目录与占用，确认后才会写入。")}
              </p>
            </div>
            <div className="grid grid-cols-3 gap-2 text-center">
              <div className="rounded-lg bg-surface-2 px-2 py-2">
                <div className="text-sm font-semibold">{preview.rules.length}</div>
                <div className="text-2xs text-text-muted">{t("条规则")}</div>
              </div>
              <div className="rounded-lg bg-surface-2 px-2 py-2">
                <div className="text-sm font-semibold">{formatBytes(preview.totalBytes)}</div>
                <div className="text-2xs text-text-muted">{t("本机占用")}</div>
              </div>
              <div className="rounded-lg bg-surface-2 px-2 py-2">
                <div className="text-sm font-semibold">{preview.wouldEnable ? t("安装后启用") : t("安装后停用")}</div>
                <div className="text-2xs text-text-muted">{preview.verified ? t("官方来源") : t("第三方来源")}</div>
              </div>
            </div>
            <div className="max-h-64 space-y-2 overflow-y-auto pr-1">
              {preview.rules.map((r) => (
                <div key={r.id} className="rounded-lg border border-border px-3 py-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-xs font-medium">{r.name}</span>
                    <code className="rounded bg-surface-2 px-1 py-0.5 font-mono text-2xs text-text-muted">{r.risk}</code>
                    <span className="ml-auto text-2xs text-text-muted">{formatBytes(r.measuredBytes)}</span>
                  </div>
                  {r.targets && r.targets.length > 0 && (
                    <ul className="mt-1 space-y-0.5">
                      {r.targets.map((target) => (
                        <li key={target} className="break-all font-mono text-2xs text-text-secondary">{target}</li>
                      ))}
                    </ul>
                  )}
                  {r.discover && (
                    <p className="mt-1 text-2xs text-text-muted">{t("按标记文件在目录下查找，安装后随扫描定位。")}</p>
                  )}
                  {!r.discover && (!r.targets || r.targets.length === 0) && (
                    <p className="mt-1 text-2xs text-text-muted">{t("本机暂无对应目录，装后不占空间。")}</p>
                  )}
                </div>
              ))}
            </div>
            {preview.unknownPaths.length > 0 && (
              <div className="rounded-lg bg-surface-2 px-3 py-2 text-2xs text-text-secondary">
                <div className="mb-1 text-text-muted">{t("以下路径不会被测量（安装后仍受安全策略拦截）：")}</div>
                {preview.unknownPaths.map((u) => <div key={u} className="break-all">· {u}</div>)}
              </div>
            )}
            {preview.conflicts.length > 0 && (
              <p className="text-2xs text-text-muted">
                {t("有 {n} 条规则与已有规则同 ID（{ids}）。默认不会覆盖内置规则，开启「允许修改内置规则」后才会生效。", {
                  n: preview.conflicts.length,
                  ids: preview.conflicts.join(", "),
                })}
              </p>
            )}
            <div className="flex justify-end gap-2 border-t border-border pt-3">
              <Button size="sm" onClick={() => setPreview(null)}>{t("取消")}</Button>
              <Button size="sm" variant="primary" icon={Download} onClick={() => void confirmInstall()}>
                {preview.pack.installed ? t("确认更新") : t("确认安装")}
              </Button>
            </div>
          </div>
        )}
      </Modal>

      <Modal
        open={uninstallConfirm !== null}
        onClose={() => setUninstallConfirm(null)}
        label={t("卸载规则包")}
      >
        <div className="space-y-4">
          <h2 className="text-sm font-semibold">{t("卸载规则包")}</h2>
          <p className="text-xs leading-relaxed text-text-secondary">
            {t("确定卸载")} {uninstallConfirm?.name}？{t("卸载后该规则包的规则不再参与扫描。")}
          </p>
          <div className="flex justify-end gap-2">
            <Button size="sm" onClick={() => setUninstallConfirm(null)}>{t("取消")}</Button>
            <Button
              size="sm"
              variant="danger"
              icon={RotateCcw}
              disabled={!uninstallConfirm}
              onClick={() => {
                if (uninstallConfirm) void runPackAction(uninstallConfirm.id, () => uninstallRulePack(uninstallConfirm.id), "规则包已卸载");
              }}
            >
              {t("卸载")}
            </Button>
          </div>
        </div>
      </Modal>
    </ToolPageShell>
  );
}
