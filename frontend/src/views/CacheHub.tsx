import { useMemo, useState } from "react";
import { useScrollFade } from "@/lib/useScrollFade";
import { Filter, LayoutGrid, Settings2, Sparkles } from "lucide-react";
import type { CacheSource, SourceCategory } from "@/services/types";
import { useScanStore } from "@/stores/scanStore";
import { useSelectionStore } from "@/stores/selectionStore";
import { useSettingsStore } from "@/stores/settingsStore";
import { TimeBucketChart } from "@/components/TimeBucketChart";
import { TargetSpacePicker } from "@/components/TargetSpacePicker";
import { SizeText } from "@/components/SizeText";
import { SourceCard, sourceBytes, sourceCheckState } from "@/components/SourceCard";
import { CATEGORY_META, categoryLabel, vendorLabel } from "@/lib/vendors";
import { ItemKind } from "@/services/types";
import { EmptyState } from "@/components/EmptyState";
import { HubScanningState } from "@/components/HubScanningState";
import { useT } from "@/lib/i18n";
import { FdaNotice } from "@/components/FdaNotice";
import { Hint } from "@/components/Hint";

/** 排序方式。 */
type SortKey = "size" | "name" | "regen";

const SORTS: { key: SortKey; label: string }[] = [
  { key: "size", label: "按大小" },
  { key: "name", label: "按名称" },
  { key: "regen", label: "按风险" },
];

/** 风险排序权重：可再生在前，不可恢复在后。 */
const REGEN_RANK: Record<string, number> = { regenerable: 0, redownload: 1, destructive: 2 };

const ALL_FILTER = "all";
type CategoryFilter = SourceCategory | typeof ALL_FILTER;

/** 分类按 order 排序，保证汇总页的分组顺序稳定。 */
const CATEGORIES = (Object.keys(CATEGORY_META) as SourceCategory[]).sort(
  (a, b) => CATEGORY_META[a].order - CATEGORY_META[b].order,
);

/** Kind 显示名称映射。 */
const kindLabelMap: Record<ItemKind, string> = {
  cache: "缓存",
  session: "会话",
  model: "模型",
  log: "日志",
};

/** 返回 Kind 的中文显示名称。 */
function kindLabel(kind: ItemKind): string {
  return kindLabelMap[kind] ?? kind;
}

/** 按 Kind 主分层，Category 次分层的汇总组。 */
interface GroupType {
  kind: ItemKind;
  category: SourceCategory;
  label: string; // combined label like "Cache (browser)"
  count: number;
  total: number;
  selectedCount: number;
  sources: CacheSource[];
}

/** 汇总页：按 Kind（数据内在类型，agent 无关）作为主分层，
 * Category（来自规则的 category 字段）作为次分层，
 * Vendor（品牌）在 Kind 内部再分组。
 * 这样实现：同一 Agent 的不同数据类型会被自然分开，
 * 同一数据类型的不同 Agent 会被归在同一组。
 */
export function CacheHub({
  onOpenSource,
  onOpenSettings,
}: {
  onOpenSource: (id: string) => void;
  onOpenSettings: () => void;
}) {
  const scrollRef = useScrollFade<HTMLDivElement>();
  // 细粒度订阅：整店订阅会让扫描进度每帧都触发整个结果列表重渲染。
  const summary = useScanStore((s) => s.summary);
  const startScan = useScanStore((s) => s.startScan);
  const scanning = useScanStore((s) => s.state === "scanning");
  const t = useT();
  const { selected, setRuleChecked } = useSelectionStore();
  const [filter, setFilter] = useState<CategoryFilter>(ALL_FILTER);
  const [bucket, setBucket] = useState<number | null>(null);
  const ignoredRuleIds = useSettingsStore((s) => s.settings.ignoredRuleIds);
  const timeBuckets = useSettingsStore((s) => s.settings.timeBuckets);
  const scanCategories = useSettingsStore((s) => s.settings.scanCategories);
  const [sort, setSort] = useState<SortKey>("size");
  // 结果页大小筛选（MB），0 = 不限。与设置项 minItemMB/maxItemMB 同步，用户可直接在此调整。
  const minItemMB = useSettingsStore((s) => s.settings.minItemMB);
  const maxItemMB = useSettingsStore((s) => s.settings.maxItemMB);
  const updateSetting = useSettingsStore((s) => s.update);

  const groups = useMemo<GroupType[]>(() => {
    if (!summary) return [];
    const cmp = (a: CacheSource, b: CacheSource): number => {
      switch (sort) {
        case "name":
          return a.name.localeCompare(b.name);
        case "regen":
          return (REGEN_RANK[b.worstRegenerability] ?? 0) - (REGEN_RANK[a.worstRegenerability] ?? 0);
        case "size":
          return sourceBytes(b) - sourceBytes(a);
      }
    };

    // 第一步：按 Kind 分组 - 使用 Kind 作为主要分层
    // CacheSource 有 items 数组，从第一个 item 获取 kind
    const byKind = new Map<ItemKind, CacheSource[]>();
    // 第二步：在每个 Kind 内部，按 Category 分组
    const byKindKindCat = new Map<ItemKind, Map<SourceCategory, CacheSource[]>>();

    for (const s of summary.sources) {
      if (filter !== ALL_FILTER && s.category !== filter) continue;
      if (ignoredRuleIds.includes(s.id)) continue;
      // 大小筛选在候选项级别进行：任一子项落在区间内即保留该来源。
      if (minItemMB > 0 || maxItemMB > 0) {
        const lo = minItemMB * 1024 * 1024;
        const hi = maxItemMB > 0 ? maxItemMB * 1024 * 1024 : Infinity;
        if (!s.items.some((i) => i.bytes >= lo && i.bytes <= hi)) continue;
      }
      if (bucket !== null) {
        const days = s.items?.[0]?.lastUsedDaysAgo;
        if (days === null || days === undefined || days < 0) continue;
        const edges = timeBuckets.length > 1 ? timeBuckets : [0, 1, 3, 7, 14, 30, 90, 180, 365];
        let idx = edges.length - 1;
        for (let i = 0; i < edges.length - 1; i++) {
          if (days >= edges[i] && days < edges[i + 1]) {
            idx = i;
            break;
          }
        }
        if (edges[idx] !== bucket) continue;
      }
      // 从 items 中获取 kind（假设每个 CacheSource 有至少一个 item）
      const itemKind = s.items?.[0]?.kind ?? "cache" as ItemKind;
      // 按 Kind 分组
      const kindList = byKind.get(itemKind) ?? [];
      kindList.push(s);
      byKind.set(itemKind, kindList);

      // 在 Kind 内部按 Category 分组
      const catMap = byKindKindCat.get(itemKind) ?? new Map<SourceCategory, CacheSource[]>();
      const existing = catMap.get(s.category) ?? [];
      existing.push(s);
      catMap.set(s.category, existing);
      byKindKindCat.set(itemKind, catMap);
    }

    // 按 Kind order 排序（缓存 > session > model > log 的优先级）
    const kindOrder: Record<ItemKind, number> = {
      cache: 0,
      session: 1,
      model: 2,
      log: 3,
    };

    // 为每个 Kind 构建分组
    const resultGroups: GroupType[] = [];
    const sortedKinds = Array.from(byKind.entries()).sort(
      ([a], [b]) => (kindOrder[a] ?? 5) - (kindOrder[b] ?? 5),
    );

    for (const [kindRaw] of sortedKinds) {
      const kindItem = kindRaw as ItemKind;
      const catMap = byKindKindCat.get(kindItem)!;
      // 按 Category order 排序
      const catEntries = Array.from(catMap.entries());
      catEntries.sort((a, b) => {
        const catA = CATEGORY_META[a[0] as SourceCategory]?.order ?? 99;
        const catB = CATEGORY_META[b[0] as SourceCategory]?.order ?? 99;
        return catA - catB;
      });

      // 为一个 Category 构建一个 Group；来源在分类内统一排序，不再按 Vendor 拆组。
      for (const [category, catSources] of catEntries) {
        const sources = [...catSources].sort(cmp);
        resultGroups.push({
          kind: kindItem,
          category,
          label: `${categoryLabel(category)} (${kindLabel(kindItem)})`,
          count: sources.length,
          total: sources.reduce((acc, s) => acc + sourceBytes(s), 0),
          selectedCount: sources.filter((s) => sourceCheckState(s, selected) !== "none").length,
          sources,
        });
      }
    }

    return resultGroups;
  }, [summary, filter, bucket, ignoredRuleIds, timeBuckets, sort, selected, minItemMB, maxItemMB]);

  // 扫描中整页接管：即使已有上次结果（重新扫描）也显示专属扫描态。
  // 放在所有 hooks 之后、!summary 分支之前。
  if (scanning) return <HubScanningState />;

  if (!summary) {
    return (
      <EmptyState
        variant="scanning"
        title={t("还没有扫描结果")}
        description={t("扫描后这里会显示可清理的缓存来源")}
        actionLabel={t("开始扫描")}
        actionIcon={Sparkles}
        onAction={() => void startScan()}
      />
    );
  }
  if (summary.sources.length === 0) {
    return (
      <EmptyState
        title={t("没有可清理的缓存")}
        description={t("当前所选分类下没有匹配项，可以放宽范围")}
        actionLabel={t("调整扫描分类")}
        actionIcon={Settings2}
        onAction={onOpenSettings}
      />
    );
  }

  const filterOptions: { key: CategoryFilter; label: string }[] = [
    { key: ALL_FILTER, label: "全部" },
    ...CATEGORIES.map((c) => ({ key: c as CategoryFilter, label: categoryLabel(c) })),
  ];

  // 卡片勾选：未全选则全选，已全选则全部取消。
  const toggleSource = (s: CacheSource) => {
    const checked = sourceCheckState(s, selected) !== "all";
    for (const i of s.items) {
      if (i.selectable !== false) setRuleChecked(i.id, checked);
    }
  };

  return (
    <div ref={scrollRef} className={`scroll-fade flex-1 overflow-auto p-6 ${selected.size > 0 ? "pb-24" : ""}`}>
      <FdaNotice />
      <div className="mb-4 flex items-center justify-between gap-4">
        <h1 className="text-lg font-semibold">缓存汇总</h1>
        <div className="flex items-center gap-2">
          <label className="flex items-center gap-1 text-2xs text-text-muted">
            ≥
            <input
              type="number"
              min={0}
              value={minItemMB}
              onChange={(e) => updateSetting("minItemMB", Math.max(0, Number(e.target.value) || 0))}
              className="focus-ring h-[var(--control-h)] w-14 rounded-lg border border-border bg-surface-2 px-1.5 text-2xs text-text"
              aria-label={t("最小大小 MB")}
            />
            MB
          </label>
          <label className="flex items-center gap-1 text-2xs text-text-muted">
            ≤
            <input
              type="number"
              min={0}
              value={maxItemMB}
              onChange={(e) => updateSetting("maxItemMB", Math.max(0, Number(e.target.value) || 0))}
              className="focus-ring h-[var(--control-h)] w-14 rounded-lg border border-border bg-surface-2 px-1.5 text-2xs text-text"
              aria-label={t("最大大小 MB")}
            />
            MB
          </label>
          {SORTS.map((s) => (
            <button
              key={s.key}
              type="button"
              onClick={() => setSort(s.key)}
              className={`focus-ring interactive h-[var(--control-h)] rounded-lg px-2.5 text-2xs font-medium ${
                sort === s.key ? "bg-accent-soft text-accent" : "text-text-secondary hover:bg-surface-2"
              }`}
            >
              {s.label}
            </button>
          ))}
        </div>
      </div>

      <TargetSpacePicker
        items={summary.sources.flatMap((s) => s.items)}
        onPick={(ids) => useSelectionStore.getState().selectMany(ids)}
      />

      <div className="mb-5 flex flex-wrap gap-1">
        {filterOptions.map((f) => (
          <button
            key={f.key}
            type="button"
            onClick={() => setFilter(f.key)}
            className={`focus-ring interactive h-[var(--control-h)] rounded-lg px-2.5 text-2xs font-medium ${
              filter === f.key ? "bg-accent-soft text-accent" : "text-text-secondary hover:bg-surface-2"
            }`}
          >
            {f.label}
          </button>
        ))}
      </div>

      <TimeBucketChart
        items={summary.sources
          .filter((s) => !ignoredRuleIds.includes(s.id))
          .flatMap((s) => s.items)}
        active={bucket}
        onChange={setBucket}
      />

      {groups.length === 0 ? (
        filter !== ALL_FILTER && scanCategories.length > 0 && !scanCategories.includes(filter as SourceCategory) ? (
          <EmptyState
            variant="filtered"
            icon={Filter}
            title={t("该分类未参与本次扫描")}
            description={t("在设置中勾选该分类后重新扫描")}
            actionLabel={t("调整扫描分类")}
            actionIcon={Settings2}
            onAction={onOpenSettings}
          />
        ) : (
          <EmptyState
            variant="filtered"
            icon={Filter}
            title={t("该分类下没有缓存")}
            description={t("换个分类看看，或恢复显示全部")}
            actionLabel={t("查看全部")}
            actionIcon={LayoutGrid}
            onAction={() => setFilter(ALL_FILTER)}
          />
        )
      ) : (
        <div className="flex flex-col gap-3">
          {groups.map((g) => (
            <section key={g.kind.toString() + g.category} className="card p-2">
              <div className="flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left">
                <span className="flex-1 text-md font-semibold">{g.label}</span>
                <span className="text-xs text-text-muted">
                  {g.count} 个来源 · 已选 {g.selectedCount}
                </span>
                <SizeText bytes={g.total} className="w-24 text-right" />
              </div>
              <div
                className="grid gap-3 p-3"
                style={{ gridTemplateColumns: "repeat(auto-fill, minmax(220px, 1fr))" }}
              >
                {g.sources.map((s) => {
                  const risk = s.items?.[0]?.risk;
                  const dim = risk === "unknown" || risk === "measure_only";
                  return (
                    <Hint content={vendorLabel(s.vendor)}><div key={s.id} className={dim ? "opacity-60" : undefined}>
                      <SourceCard
                        source={s}
                        state={sourceCheckState(s, selected)}
                        onToggle={() => toggleSource(s)}
                        onOpen={() => onOpenSource(s.id)}
                      />
                    </div></Hint>
                  );
                })}
              </div>
            </section>
          ))}
        </div>
      )}
    </div>
  );
};