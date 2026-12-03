import { VirtualList } from "@/components/VirtualList";
import { t } from "@/lib/i18n";
import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Events } from "@wailsio/runtime";
import { useScrollFade } from "@/lib/useScrollFade";
import type { ReactNode } from "react";
import { ChevronDown, ChevronRight, FileText, Folder, Lock, Package, Search, Sparkles, Square } from "lucide-react";
import { Button } from "@/components/Button";
import type { CacheItem, CacheSource, Explanation } from "@/services/types";
import { listChildren } from "@/services/api";
import type { ChildEntry } from "@/services/api";
import { useSelectionStore } from "@/stores/selectionStore";
import { dirCacheKey, useChildStore } from "@/stores/childStore";
import { SizeText } from "@/components/SizeText";
import { showToast } from "@/stores/toastStore";
import { RegenerabilityPill, TypePill } from "@/components/pills";
import { TriStateCheckbox } from "@/components/TriStateCheckbox";
import { Drawer } from "@/components/Drawer";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { Modal } from "@/components/Modal";
import { runElevatedGuide } from "@/services/api";
import { ruleCheckState, sourceBytes, sourceCheckState } from "@/components/SourceCard";
import { formatBytes, formatCount, formatDaysAgo } from "@/lib/format";
import { copyText } from "@/lib/clipboard";
import { categoryLabel, getVendorLogo, vendorLabel } from "@/lib/vendors";
import { useSettingsStore } from "@/stores/settingsStore";
import { AiExplainService } from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import type { AiExplainDeltaDTO, AiExplainDoneDTO } from "../../bindings/github.com/HanoCode/CachePal/internal/services/models.js";
import { Hint } from "@/components/Hint";

/** 右侧抽屉展示的对象：一个缓存项，或其下的某个文件/文件夹。 */
interface Target {
  item: CacheItem;
  child?: ChildEntry;
}

/** 不可选项点击时给出具体原因，避免按钮缺失导致用户困惑。 */
function lockedToast(item: CacheItem) {
  const reason = item.deleteEffect || t("这些项由引擎锁定，不提供清理；只列出大小供参考");
  showToast(t("不可选中：{reason}", { reason }), "info");
}

/**
 * 明细页：每个规则展开后，由后端只读列出路径下的一层文件和文件夹。
 * 文件夹可逐级点击展开直到具体文件；只有具体文件可勾选，文件夹仅导航。
 * 点击名称打开右侧详情抽屉，点击卡片展开/收起子项列表。
 */
export function SourceDetail({
  source,
  onBack,
  embedded = false,
  onPickRegenerable,
}: {
  source: CacheSource;
  onBack: () => void;
  embedded?: boolean;
  onPickRegenerable?: () => void;
}) {
  const scrollRef = useScrollFade<HTMLDivElement>();
  const selected = useSelectionStore((s) => s.selected);
  const setRuleChecked = useSelectionStore((s) => s.setRuleChecked);
  const setChildChecked = useSelectionStore((s) => s.setChildChecked);

  const [target, setTarget] = useState<Target | null>(null);
  const [infoOpen, setInfoOpen] = useState(false);
  // 展开/加载/错误都按「规则 ID + 目录路径」缓存键，支持逐级下钻。
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const dirLists = useChildStore((s) => s.dirLists);
  const setDirKids = useChildStore((s) => s.setDirKids);
  const [loading, setLoading] = useState<Set<string>>(new Set());
  const [errors, setErrors] = useState<Record<string, string>>({});

  const state = sourceCheckState(source, selected);

  // 卡片级勾选：未全选则全选，已全选则全部取消。全是锁定项时给出原因。
  const toggleSource = () => {
    const checked = state !== "all";
    let actionable = 0;
    for (const i of source.items) {
      if (i.selectable !== false) {
        setRuleChecked(i.id, checked);
        actionable++;
      }
    }
    if (actionable === 0 && source.items.length > 0) lockedToast(source.items[0]);
  };

  // 每次展开都重新列出，使列表反映磁盘当前状态，并刷新后端快照。
  const loadingRef = useRef(new Set<string>());
  const load = useCallback(async (ruleId: string, dirPath: string) => {
    const key = dirCacheKey(ruleId, dirPath);
    if (loadingRef.current.has(key)) return;
    loadingRef.current.add(key);
    setLoading((p) => new Set(p).add(key));
    try {
      const list = await listChildren(ruleId, dirPath);
      setDirKids(ruleId, dirPath, list);
      setErrors((p) => {
        const n = { ...p };
        delete n[key];
        return n;
      });
    } catch (e) {
      setErrors((p) => ({ ...p, [key]: e instanceof Error ? e.message : t("读取失败") }));
    } finally {
      loadingRef.current.delete(key);
      setLoading((p) => {
        const n = new Set(p);
        n.delete(key);
        return n;
      });
    }
  }, [setDirKids]);

  // 展开/收起某一层：dirPath 为空表示规则根，非空表示下钻到的子目录。
  const toggleDir = useCallback((item: CacheItem, dirPath: string) => {
    const key = dirCacheKey(item.id, dirPath);
    const open = expanded.has(key);
    setExpanded((p) => {
      const n = new Set(p);
      if (open) n.delete(key);
      else n.add(key);
      return n;
    });
    if (!open) void load(item.id, dirPath);
  }, [expanded, load]);

  // 整条规则的勾选。不可选项（protected/unknown）不响应。
  const toggleItem = useCallback((item: CacheItem) => {
    if (item.selectable === false) return;
    setRuleChecked(item.id, ruleCheckState(item.id, selected) !== "all");
  }, [selected, setRuleChecked]);

  // 文件是否显示为选中：整条选中时其下文件也视为选中。
  const childOn = useCallback((item: CacheItem, c: ChildEntry) => selected.has(item.id) || selected.has(c.key), [selected]);

  // 只勾选具体文件；siblingKeys 为同层全部文件，用于整条选中时的拆分。
  const toggleChild = useCallback((item: CacheItem, dirPath: string, c: ChildEntry) => {
    const list = dirLists[dirCacheKey(item.id, dirPath)] ?? [];
    const siblingKeys = list.filter((x) => !x.isDir).map((x) => x.key);
    setChildChecked(item.id, siblingKeys, c.key, !childOn(item, c));
  }, [dirLists, setChildChecked, childOn]);

  const openItem = useCallback((item: CacheItem) => {
    setTarget({ item });
    setInfoOpen(true);
  }, []);
  const openChild = useCallback((item: CacheItem, child: ChildEntry) => {
    setTarget({ item, child });
    setInfoOpen(true);
  }, []);

  const stateText = state === "all" ? t("已全选") : state === "partial" ? t("部分选中") : t("未选中");

  // Purrge 式分组：safe → 首要清理；其余可选项 → 需你决定；不可选 → 仅测量。
  const primary = source.items.filter(
    (i) => i.selectable !== false && i.regenerability === "regenerable",
  );
  const review = source.items.filter(
    (i) => i.selectable !== false && i.regenerability !== "regenerable",
  );
  const locked = source.items.filter((i) => i.selectable === false);
  const primaryBytes = primary.reduce((a, i) => a + i.bytes, 0);
  const maxBytes = Math.max(1, ...source.items.map((i) => i.bytes));

  const rowProps = useMemo(() => ({
    dirLists,
    expanded,
    loading,
    errors,
    childOn,
    onDirExpand: toggleDir,
    onChildToggle: toggleChild,
    onChildOpen: openChild,
  }), [dirLists, expanded, loading, errors, childOn, toggleDir, toggleChild, openChild]);

  return (
    <div ref={scrollRef} className={`${embedded ? "deep-clean-embedded" : "deep-clean-page flex min-h-0 flex-1 flex-col overflow-hidden"}`}>
      {!embedded && <div className="deep-clean-header flex shrink-0 items-center gap-3 border-b border-border px-5 py-3">
        <div className="min-w-0 flex-1">
          <BreadcrumbBack
            parent={t("扫描概览")}
            current={source.name}
            onBack={onBack}
            size={15}
            icon={getVendorLogo(source.vendor)
              ? <img src={getVendorLogo(source.vendor) ?? undefined} alt="" className="size-4 shrink-0 object-contain" />
              : <Package size={13} className="shrink-0" />}
          />
          <div className="mt-0.5 text-2xs text-text-muted">
            {categoryLabel(source.category)} · {vendorLabel(source.vendor)}
          </div>
        </div>
        <div className="flex items-center gap-3 rounded-lg border border-border bg-surface px-3 py-2">
          <div className="min-w-28">
            <div className="text-2xs text-text-muted">{t("本次可清理")}</div>
            <SizeText bytes={sourceBytes(source)} className="text-md font-semibold" />
          </div>
          <div className="h-1.5 w-20 overflow-hidden rounded-full bg-surface-2">
            <div className="h-full w-2/3 rounded-full bg-accent" />
          </div>
        </div>
      </div>}
      <div className={embedded ? "" : "deep-clean-body flex min-h-0 flex-1"}>
        {!embedded && <aside className="deep-clean-sidebar flex w-[260px] shrink-0 flex-col border-r border-border bg-surface-2/40"><div className="border-b border-border px-4 py-3"><div className="flex items-center justify-between gap-2"><span className="text-sm font-semibold">{t("清理分类")}</span><span className="tabular text-2xs text-text-muted">{t("{n} 项", { n: source.items.length })}</span></div><div className="relative mt-3"><Search size={13} className="absolute left-2.5 top-1/2 z-10 -translate-y-1/2 text-text-muted" /><input aria-label={t("搜索清理项")} placeholder={t("搜索清理项")} className="h-8 w-full rounded-md border border-border bg-surface pl-8 pr-2 text-xs outline-none focus:border-accent" /></div></div><div className="min-h-0 flex-1 overflow-auto p-2"><button type="button" onClick={toggleSource} className="deep-clean-category flex w-full items-center gap-3 rounded-lg px-3 py-3 text-left"><span className="flex h-8 w-8 items-center justify-center rounded-md bg-accent-soft text-accent">{getVendorLogo(source.vendor) ? <img src={getVendorLogo(source.vendor) ?? undefined} alt="" className="h-5 w-5 object-contain" /> : <Package size={17} />}</span><span className="min-w-0 flex-1"><span className="block truncate text-sm font-medium">{source.name}</span><span className="mt-0.5 block text-2xs text-text-muted">{stateText} · {formatBytes(sourceBytes(source))}</span></span><TriStateCheckbox checked={state === "all"} indeterminate={state === "partial"} onChange={toggleSource} label={t("选择 {n} 全部项", { n: source.name })} /></button></div></aside>}
        <section className={embedded ? "deep-clean-list min-w-0" : "deep-clean-list min-w-0 flex-1 overflow-auto"}>
          <div className="flex items-center justify-between border-b border-border px-5 py-3"><div><h2 className="text-md font-semibold">{source.name}</h2><p className="mt-0.5 text-2xs text-text-muted">{t("选择项目，点击项目行查看文件和文件夹")}</p></div><div className="flex items-center gap-2">{onPickRegenerable && <Button variant="secondary" size="sm" onClick={onPickRegenerable}>{t("仅勾选可再生项")}</Button>}<TriStateCheckbox checked={state === "all"} indeterminate={state === "partial"} onChange={toggleSource} label={t("选择 {n} 全部项", { n: source.name })} /><span className="text-xs text-text-secondary">{stateText}</span></div></div>
          <div className="p-4">
            {primary.length > 0 && <Group title={t("首要清理")} tone="safe" hint={t("可以自动重建的缓存，删除不会丢数据，已默认勾选")} count={primary.length} bytes={primaryBytes} onDeselectAll={() => primary.forEach((i) => setRuleChecked(i.id, false))}>{primary.map((item) => <ReviewRow key={item.id} item={item} checked={ruleCheckState(item.id, selected)} maxBytes={maxBytes} isOpen={expanded.has(dirCacheKey(item.id, ""))} onToggle={toggleItem} onOpen={openItem} {...rowProps} />)}</Group>}
            {review.length > 0 && <Group title={t("需你决定")} tone="review" hint={t("删除后需要重新下载或可能丢失历史，逐项确认后再勾选")} count={review.length} bytes={review.reduce((a, i) => a + i.bytes, 0)}>{review.map((item) => <ReviewRow key={item.id} item={item} checked={ruleCheckState(item.id, selected)} maxBytes={maxBytes} isOpen={expanded.has(dirCacheKey(item.id, ""))} onToggle={toggleItem} onOpen={openItem} {...rowProps} />)}</Group>}
            {locked.length > 0 && <Group title={t("仅测量")} tone="locked" hint={t("这些项由引擎锁定，不提供清理；只列出大小供参考")} count={locked.length} bytes={locked.reduce((a, i) => a + i.bytes, 0)}>{locked.map((item) => <ReviewRow key={item.id} item={item} checked="none" maxBytes={maxBytes} isOpen={expanded.has(dirCacheKey(item.id, ""))} onToggle={toggleItem} onOpen={openItem} {...rowProps} />)}</Group>}
          </div>
        </section>
      </div>

      <Drawer open={infoOpen} onClose={() => setInfoOpen(false)} title={target?.child ? t("文件详情") : t("项详情")}>
        {target && <TargetInfo target={target} />}
      </Drawer>
    </div>
  );
}

/** 分组头：色点 + 标题 + 数量 + 提示 + 右侧合计（Purrge 式）。 */
function Group({
  title,
  tone,
  hint,
  count,
  bytes,
  onDeselectAll,
  children,
}: {
  title: string;
  tone: "safe" | "review" | "locked";
  hint: string;
  count: number;
  bytes: number;
  onDeselectAll?: () => void;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(true);
  const dot =
    tone === "safe" ? "bg-regenerable" : tone === "review" ? "bg-redownload" : "bg-border-strong";
  return (
    <section className="mb-5">
      <div className="mb-2 flex items-center gap-2">
        <button
          type="button"
          onClick={() => setOpen(!open)}
          aria-expanded={open}
          className="focus-ring rounded-sm p-0.5 text-text-muted hover:text-text"
        >
          <ChevronDown
            size={14}
            className={open ? "transition-transform" : "-rotate-90 transition-transform"}
          />
        </button>
        <span className={`h-2 w-2 rounded-full ${dot}`} />
        <span className="text-md font-semibold">{title}</span>
        <span className="tabular text-xs text-text-muted">{t("{n} 项", { n: count })}</span>
        <span className="truncate text-xs text-text-muted">{hint}</span>
        <span className="flex-1" />
        {onDeselectAll && (
          <button
            type="button"
            onClick={onDeselectAll}
            className="focus-ring interactive rounded px-1 text-2xs font-medium text-accent hover:underline"
          >
            {t("全不选")}
          </button>
        )}
        <span className="tabular text-sm font-semibold tabular-nums">{formatBytes(bytes)}</span>
      </div>
      {open && <div className="card overflow-hidden">{children}</div>}
    </section>
  );
}

/** 审查行：勾选 + 名称/路径 + meter 比例条 + 大小 + 展开。 */
const ReviewRow = memo(function ReviewRow({
  item,
  checked,
  maxBytes,
  isOpen,
  dirLists,
  expanded,
  loading,
  errors,
  childOn,
  onToggle,
  onOpen,
  onDirExpand,
  onChildToggle,
  onChildOpen,
}: {
  item: CacheItem;
  checked: "all" | "partial" | "none";
  maxBytes: number;
  isOpen: boolean;
  dirLists: Record<string, ChildEntry[]>;
  expanded: Set<string>;
  loading: Set<string>;
  errors: Record<string, string>;
  childOn: (item: CacheItem, c: ChildEntry) => boolean;
  onToggle: (item: CacheItem) => void;
  onOpen: (item: CacheItem) => void;
  onDirExpand: (item: CacheItem, dirPath: string) => void;
  onChildToggle: (item: CacheItem, dirPath: string, c: ChildEntry) => void;
  onChildOpen: (item: CacheItem, c: ChildEntry) => void;
}) {
  const selectable = item.selectable !== false;
  const share = Math.max(0.04, item.bytes / maxBytes);
  return (
    <div className="border-b border-border last:border-b-0">
      {/* 点击卡片展开/收起子项列表；只有标题打开详情抽屉。复选框与箭头阻止冒泡，避免误触。 */}
      <div
        className="flex cursor-pointer items-center gap-3 px-4 py-3 hover:bg-surface-2"
        onClick={() => onDirExpand(item, "")}
      >
        {selectable ? (
          <span className="flex shrink-0" onClick={(e) => e.stopPropagation()}>
            <TriStateCheckbox
              checked={checked === "all"}
              indeterminate={checked === "partial"}
              onChange={() => onToggle(item)}
              label={t("选择 {n}", { n: item.displayName })}
            />
          </span>
        ) : (
          <Hint content={t("该项不可选中，查看原因")}><button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              lockedToast(item);
            }}
            aria-label={t("该项不可选中，查看原因")}
            className="focus-ring flex h-4 w-4 shrink-0 items-center justify-center rounded-[var(--radius-xs)] border border-dashed opacity-50 hover:opacity-100"
            style={{ borderColor: "var(--border-strong)" }}
          >
            <Lock size={10} className="text-text-muted" aria-hidden="true" />
          </button></Hint>
        )}
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={(e) => {
                // 标题是详情的唯一入口；阻止冒泡，避免同时展开子项列表。
                e.stopPropagation();
                onOpen(item);
              }}
              className="focus-ring truncate text-md font-medium text-text hover:text-accent"
            >
              {item.displayName}
            </button>
            {item.regenerability === "regenerable" ? (
              <span className="inline-flex h-[18px] shrink-0 items-center rounded-full bg-regenerable-soft px-1.5 text-2xs font-medium text-regenerable">
                {t("可重建")}
              </span>
            ) : (
              <RegenerabilityPill value={item.regenerability} />
            )}
          </div>
          <div className="mt-0.5 truncate font-mono text-2xs text-text-muted">{item.path}</div>
        </div>
        <div className="hidden h-1 w-28 shrink-0 overflow-hidden rounded-full bg-surface-2 sm:block">
          <div
            className={`h-full rounded-full ${
              item.regenerability === "regenerable" ? "bg-regenerable" : "bg-redownload"
            }`}
            style={{ width: `${share * 100}%` }}
          />
        </div>
        <SizeText bytes={item.bytes} className="w-20 shrink-0 text-right font-medium" />
        <button
          type="button"
          onClick={(e) => {
            // 展开按钮只展开列表，不打开详情抽屉。
            e.stopPropagation();
            onDirExpand(item, "");
          }}
          aria-expanded={isOpen}
          aria-label={t("展开或收起文件列表")}
          className="focus-ring rounded-sm p-1 text-text-muted hover:text-text"
        >
          <ChevronRight
            size={14}
            className={isOpen ? "rotate-90 transition-transform" : "transition-transform"}
          />
        </button>
      </div>

      {isOpen && (
        <div className="pb-3 pl-12 pr-4">
          <ChildRows
            item={item}
            dirPath=""
            depth={0}
            dirLists={dirLists}
            expanded={expanded}
            loading={loading}
            errors={errors}
            childOn={childOn}
            onDirExpand={onDirExpand}
            onChildToggle={onChildToggle}
            onChildOpen={onChildOpen}
          />
        </div>
      )}
    </div>
  );
});

/** 一层子项：文件可勾选并可打开详情；文件夹仅用于逐级下钻展开。 */
function ChildRows({
  item,
  dirPath,
  depth,
  dirLists,
  expanded,
  loading,
  errors,
  childOn,
  onDirExpand,
  onChildToggle,
  onChildOpen,
}: {
  item: CacheItem;
  dirPath: string;
  depth: number;
  dirLists: Record<string, ChildEntry[]>;
  expanded: Set<string>;
  loading: Set<string>;
  errors: Record<string, string>;
  childOn: (item: CacheItem, c: ChildEntry) => boolean;
  onDirExpand: (item: CacheItem, dirPath: string) => void;
  onChildToggle: (item: CacheItem, dirPath: string, c: ChildEntry) => void;
  onChildOpen: (item: CacheItem, c: ChildEntry) => void;
}) {
  const key = dirCacheKey(item.id, dirPath);
  const list = dirLists[key] ?? [];
  const isLoading = loading.has(key);
  const error = errors[key];
  const selectable = item.selectable !== false;

  return (
    <div className={depth > 0 ? "ml-3 border-l border-border pl-2" : ""}>
      {isLoading && <div className="py-2 text-xs text-text-muted">{t("读取中…")}</div>}
      {!isLoading && error && <div className="py-2 text-xs text-destructive">{error}</div>}
      {!isLoading && !error && list.length === 0 && (
        <div className="py-2 text-xs text-text-muted">{t("没有可列出的文件")}</div>
      )}
      <VirtualList items={list} itemKey={(c) => c.key} label={t("文件列表")} estimateSize={36} maxHeight={360} renderItem={(c) => {
        const dirOpen = expanded.has(dirCacheKey(item.id, c.path));
        return (
          <div key={c.key}>
            <div className="flex h-9 items-center gap-3 rounded-lg px-2 hover:bg-surface-2">
              {!selectable ? (
                <Hint content={t("该项不可选中，查看原因")}><button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    lockedToast(item);
                  }}
                  aria-label={t("该项不可选中，查看原因")}
                  className="focus-ring flex h-4 w-4 shrink-0 items-center justify-center rounded-[var(--radius-xs)] border border-dashed opacity-50 hover:opacity-100"
                  style={{ borderColor: "var(--border-strong)" }}
                >
                  <Lock size={10} className="text-text-muted" aria-hidden="true" />
                </button></Hint>
              ) : c.isDir ? (
                <span className="h-4 w-4 shrink-0" aria-hidden="true" />
              ) : (
                <TriStateCheckbox
                  checked={childOn(item, c)}
                  onChange={() => onChildToggle(item, dirPath, c)}
                  label={t("选择 {n}", { n: c.name })}
                />
              )}
              {c.isDir ? (
                <button
                  type="button"
                  onClick={() => onDirExpand(item, c.path)}
                  aria-expanded={dirOpen}
                  className="focus-ring flex min-w-0 flex-1 items-center gap-2 text-left text-sm"
                >
                  <ChevronRight
                    size={12}
                    className={dirOpen ? "rotate-90 transition-transform" : "transition-transform"}
                  />
                  <Folder size={14} className="shrink-0 text-text-muted" />
                  <span className="truncate">{c.name}</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => onChildOpen(item, c)}
                  className="focus-ring flex min-w-0 flex-1 items-center gap-2 text-left text-sm"
                >
                  <FileText size={14} className="shrink-0 text-text-muted" />
                  <span className="truncate">{c.name}</span>
                </button>
              )}
              <span className="text-xs text-text-muted">{t("{n} 项", { n: formatCount(c.itemCount) })}</span>
              <SizeText bytes={c.sizeBytes} className="w-24 text-right" />
            </div>
            {c.isDir && dirOpen && (
              <ChildRows
                item={item}
                dirPath={c.path}
                depth={depth + 1}
                dirLists={dirLists}
                expanded={expanded}
                loading={loading}
                errors={errors}
                childOn={childOn}
                onDirExpand={onDirExpand}
                onChildToggle={onChildToggle}
                onChildOpen={onChildOpen}
              />
            )}
          </div>
        );
      }} />
    </div>
  );
}

function InfoRow({ label, value }: { label: string; value: ReactNode }) {
  return (
    <div className="flex items-start justify-between gap-3 border-b border-border py-2 text-sm">
      <span className="shrink-0 text-text-muted">{label}</span>
      <span className="min-w-0 break-all text-right">{value}</span>
    </div>
  );
}

/** 抽屉内容：子项显示该文件/文件夹的详情；规则项显示整条规则的详情与路径。 */
function ExplanationPanel({ explanation }: { explanation?: Explanation }) {
  if (!explanation) return null;
  const rows: [string, string][] = [
    [t("是什么"), explanation.what],
    [t("用途"), explanation.purpose],
    [t("风险"), explanation.risk],
    [t("不删影响"), explanation.keepImpact],
  ];
  // Show AI source tag and status info
  const sourceTag = explanation.source === "ai" ? <span>{t("AI 生成")}</span> : <span>{t("规则")}</span>;
  // Render AI status/error if present (from extended Explanation type with aiStatus/aiError)
  const aiExtra = explanation.aiStatus || explanation.aiError
    ? <div key="ai-extra" className="mt-2 p-2 bg-surface-3 rounded text-2xs text-text-muted">
        {explanation.aiStatus && <div>{t("AI 状态")}: {explanation.aiStatus}</div>}
        {explanation.aiError && <div>{t("AI 错误")}: {explanation.aiError}</div>}
      </div>
    : null;
  return (
    <div className="mt-2 rounded-lg border border-border bg-surface-2 p-3">
      <div className="mb-1.5 flex items-center justify-between">
        <span className="text-2xs font-semibold text-text">{t("逐项说明")}</span>
        <span className="rounded bg-surface-3 px-1.5 py-0.5 text-3xs text-text-muted">
          {sourceTag}
        </span>
      </div>
      {rows.map(([label, value]) => (
        <div key={label} className="flex gap-2 py-0.5 text-2xs">
          <span className="w-14 shrink-0 text-text-muted">{label}</span>
          <span className="text-text-secondary">{value || "—"}</span>
        </div>
      ))}
      {aiExtra}
    </div>
  );
}

/** Wails3 事件载荷防御性解包：e.data 或单元素数组。 */
function unwrapEvent(e: unknown): unknown {
  const raw = (e as { data?: unknown })?.data ?? e;
  return Array.isArray(raw) ? raw[0] : raw;
}

/**
 * 单条流式 AI 解释：增量经 ai:explain:delta 实时显示，结束后展示四要素
 * 结果与 token 用量；失败显示分类错误并可重试。仅发送条目元数据。
 */
function AiExplainBox({ item }: { item: CacheItem }) {
  const aiOn = useSettingsStore((s) => s.settings.aiExplain);
  const hasModel = useSettingsStore((s) => !!s.settings.aiModel);
  const [phase, setPhase] = useState<"idle" | "streaming" | "done" | "error">("idle");
  const [text, setText] = useState("");
  const [thinking, setThinking] = useState(false);
  const [result, setResult] = useState<AiExplainDoneDTO | null>(null);
  const reqRef = useRef<string | null>(null);

  useEffect(() => {
    // 卸载时取消进行中的请求，避免抽屉关闭后继续产生事件与计费。
    return () => {
      if (reqRef.current) AiExplainService.CancelExplain(reqRef.current);
    };
  }, []);

  if (!aiOn || !hasModel) return null;

  const start = () => {
    setPhase("streaming");
    setText("");
    setThinking(false);
    setResult(null);
    // 先注册事件监听再发起请求，避免快速完成的响应丢事件。
    let requestId: string | null = null;
    const offDelta = Events.On("ai:explain:delta", (e: unknown) => {
      const d = unwrapEvent(e) as AiExplainDeltaDTO;
      if (!d || d.requestId !== requestId) return;
      if (d.kind === "text") setText((s) => s + d.text);
      else setThinking(true);
    });
    const offDone = Events.On("ai:explain:done", (e: unknown) => {
      const d = unwrapEvent(e) as AiExplainDoneDTO;
      if (!d || requestId === null || d.requestId !== requestId) return;
      offDelta();
      offDone();
      reqRef.current = null;
      setResult(d);
      setPhase(d.status === "ok" ? "done" : d.status === "cancelled" ? "idle" : "error");
    });
    void AiExplainService.ExplainItem({
      name: item.displayName,
      kind: item.kind,
      risk: item.risk ?? "",
      category: "",
      sizeMB: item.bytes >> 20,
      itemCount: item.fileCount,
      impact: item.deleteEffect,
      ageDays: item.lastUsedDaysAgo ?? -1,
      rebuildCost: item.rebuildCost ?? "",
      rebuildCostNote: item.rebuildCostNote ?? "",
      requiresNetwork: item.requiresNetwork ?? false,
      shared: item.shared ?? false,
      affectsLoginState: item.affectsLoginState ?? false,
      postCleanHint: item.postCleanHint ?? "",
    }).then((id) => {
      requestId = id;
      reqRef.current = id;
    });
  };

  const cancel = () => {
    if (reqRef.current) AiExplainService.CancelExplain(reqRef.current);
  };

  if (phase === "idle" && !result) {
    return (
      <div className="mt-2 rounded-lg border border-dashed border-border bg-surface-2 p-3">
        <div className="flex items-center justify-between gap-3">
          <span className="flex items-center gap-1.5 text-xs text-text-secondary">
            <Sparkles size={13} aria-hidden="true" />
            {t("用 AI 解释这一条目")}
          </span>
          <Button variant="ghost" onClick={start}>
            {t("AI 解释")}
          </Button>
        </div>
      </div>
    );
  }

  if (phase === "streaming") {
    return (
      <div className="mt-2 rounded-lg border border-border bg-surface-2 p-3">
        <div className="mb-1.5 flex items-center justify-between">
          <span className="flex items-center gap-1.5 text-2xs font-semibold text-text">
            <Sparkles size={13} className="text-accent" aria-hidden="true" />
            {thinking ? t("思考中…") : t("生成中…")}
          </span>
          <button
            type="button"
            onClick={cancel}
            className="focus-ring interactive flex items-center gap-1 text-xs text-text-secondary hover:text-text"
          >
            <Square size={11} aria-hidden="true" />
            {t("停止")}
          </button>
        </div>
        <p className="max-h-24 overflow-y-auto break-all font-mono text-2xs whitespace-pre-wrap text-text-muted">
          {text || "…"}
        </p>
      </div>
    );
  }

  const rows: [string, string][] = result?.explanation
    ? [
        [t("是什么"), result.explanation.what],
        [t("用途"), result.explanation.purpose],
        [t("风险"), result.explanation.risk],
        [t("不删影响"), result.explanation.keepImpact],
      ]
    : [];

  return (
    <div className="mt-2 rounded-lg border border-border bg-surface-2 p-3">
      <div className="mb-1.5 flex items-center justify-between">
        <span className="flex items-center gap-1.5 text-2xs font-semibold text-text">
          <Sparkles size={13} className="text-accent" aria-hidden="true" />
          {t("AI 生成")}
        </span>
        <div className="flex items-center gap-2">
          {result?.promptTokens != null && result?.completionTokens != null && (
            <span className="tabular text-3xs text-text-muted">
              {result.promptTokens} + {result.completionTokens} tok
            </span>
          )}
          <button
            type="button"
            onClick={start}
            className="focus-ring interactive text-xs text-text-secondary hover:text-text"
          >
            {t("重新生成")}
          </button>
        </div>
      </div>
      {phase === "done" && rows.length > 0 ? (
        rows.map(([label, value]) => (
          <div key={label} className="flex gap-2 py-0.5 text-2xs">
            <span className="w-14 shrink-0 text-text-muted">{label}</span>
            <span className="text-text-secondary">{value || "—"}</span>
          </div>
        ))
      ) : (
        <p className="text-2xs text-redownload">{result?.err || t("解释失败，请重试")}</p>
      )}
    </div>
  );
}

function TargetInfo({ target }: { target: Target }) {
  const { item, child } = target;
  const [copied, setCopied] = useState(false);
  const [elevateConfirm, setElevateConfirm] = useState(false);
  const [elevating, setElevating] = useState(false);
  const guide = item.guide ?? [];
  const cmdText = guide.map((a) => (/\s/.test(a) ? JSON.stringify(a) : a)).join(" ");
  // 与后端闸门一致：只有 system 类 measure_only + no_path_delete 项可提权。
  const canElevate = item.risk === "measure_only" && item.noPathDelete === true && guide.length > 0;

  const doElevate = async () => {
    setElevating(true);
    try {
      const r = await runElevatedGuide(item.id, true);
      showToast(r.message || "执行完成", r.ok ? "success" : "error");
      if (r.ok) setElevateConfirm(false);
    } catch (e) {
      showToast(`提权执行失败：${String(e)}`, "error");
    } finally {
      setElevating(false);
    }
  };
  if (child) {
    return (
      <div className="flex flex-col">
        <InfoRow label={t("名称")} value={child.name} />
        <InfoRow label={t("类型")} value={child.isDir ? t("文件夹") : t("文件")} />
        <InfoRow label={t("路径")} value={<span className="font-mono text-xs">{child.path}</span>} />
        <InfoRow label={t("大小")} value={formatBytes(child.sizeBytes)} />
        <InfoRow label={t("包含")} value={t("{n} 个文件/文件夹", { n: formatCount(child.itemCount) })} />
        <InfoRow label={t("所属项")} value={item.displayName} />
        <InfoRow label={t("数据类型")} value={<TypePill value={item.kind} />} />
        <InfoRow label={t("可再生性")} value={<RegenerabilityPill value={item.regenerability} />} />
        <InfoRow label={t("风险等级")} value={item.risk ?? "—"} />
        {item.impactWarning && (
          <InfoRow label={t("清理后果")} value={
            <span className="text-xs text-redownload font-medium">{item.impactWarning}</span>
          } />
        )}
        <InfoRow label={t("删除影响")} value={item.deleteEffect || "—"} />
        <ExplanationPanel explanation={item.explanation ? { ...item.explanation, aiStatus: item.aiStatus, aiError: item.aiError } : undefined} />
        <AiExplainBox item={item} />
      </div>
    );
  }
  return (
    <>
      <div className="flex flex-col">
      <InfoRow label={t("项大小")} value={formatBytes(item.bytes)} />
      <InfoRow label={t("文件数")} value={t("{n} 个", { n: formatCount(item.fileCount) })} />
      <InfoRow label={t("最近使用")} value={formatDaysAgo(item.lastUsedDaysAgo)} />
      <InfoRow label={t("数据类型")} value={<TypePill value={item.kind} />} />
      <InfoRow label={t("可再生性")} value={<RegenerabilityPill value={item.regenerability} />} />
      <InfoRow label={t("风险等级")} value={item.risk ?? "—"} />
      {item.impactWarning && (
        <InfoRow label={t("清理后果")} value={
          <span className="text-xs text-redownload font-medium">{item.impactWarning}</span>
        } />
      )}
      <InfoRow label={t("删除影响")} value={item.deleteEffect || "—"} />
      <ExplanationPanel explanation={item.explanation} />
      <AiExplainBox item={item} />
      {guide.length > 0 && (
        <InfoRow
          label={t("官方命令")}
          value={
            <div className="flex flex-col items-end gap-1">
              <code className="break-all font-mono text-xs">
                {guide.map((a) => (/\s/.test(a) ? JSON.stringify(a) : a)).join(" ")}
              </code>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  void copyText(cmdText).then((ok) => {
                    if (ok) {
                      setCopied(true);
                      window.setTimeout(() => setCopied(false), 1500);
                    }
                  });
                }}
              >
                {copied ? t("已复制") : t("复制官方命令")}
              </Button>
              {canElevate && (
                <Button variant="danger" size="sm" onClick={() => setElevateConfirm(true)}>
                  以管理员权限执行
                </Button>
              )}
            </div>
          }
        />
      )}
      <InfoRow
        label={t("路径")}
        value={
          <div className="flex flex-col gap-1">
            {(item.paths ?? []).map((p) => (
              <span key={p} className="font-mono text-xs">
                {p}
              </span>
            ))}
          </div>
        }
      />
      </div>

      <Modal open={elevateConfirm} onClose={() => setElevateConfirm(false)} label="提权执行确认" width={460}>
        <h2 className="text-lg font-semibold">以管理员权限执行官方命令？</h2>
        <p className="mt-3 text-sm text-text-secondary">
          将由操作系统弹出授权对话框，执行以下已审核的规则命令：
        </p>
        <code className="mt-2 block break-all rounded bg-surface-2 p-2 font-mono text-xs">{cmdText}</code>
        <p className="mt-2 text-xs text-text-muted">
          此操作不经过路径删除通道，也不影响你的勾选。系统级清理不可撤销，请先确认命令含义。
        </p>
        <div className="mt-5 flex justify-end gap-2">
          <Button variant="secondary" onClick={() => setElevateConfirm(false)} disabled={elevating}>
            取消
          </Button>
          <Button variant="danger" onClick={() => void doElevate()} disabled={elevating}>
            {elevating ? "执行中…" : "确认执行"}
          </Button>
        </div>
      </Modal>
    </>
  );
}
