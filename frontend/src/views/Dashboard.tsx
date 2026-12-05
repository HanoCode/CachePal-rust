import { useState, useEffect, useMemo, useRef } from "react";
import { Sparkles, ChevronRight, Search, Package, Clock } from "lucide-react";
import { BrandMark } from "@/components/BrandMark";
import { useSelectionStore } from "@/stores/selectionStore";
import { DiskMeterCard } from "@/components/DiskMeterCard";
import { AttributionCard } from "@/components/AttributionCard";
import { TrendCard } from "@/components/TrendCard";
import { HealthSummaryCard } from "@/components/HealthSummaryCard";
import { ScanBackgroundBar, ScanProgressPanel } from "@/components/TaskProgressPanel";
import { Button } from "@/components/Button";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { formatBytes, formatScanTime } from "@/lib/format";
import { t, useT } from "@/lib/i18n";
import { useScanStore } from "@/stores/scanStore";
import { useSettingsStore } from "@/stores/settingsStore";
import { scanCustomDeepClean } from "@/services/api";
import { ScanModeButton, type FileScanMode } from "@/components/FileScanIntro";
import { VolumeScanDialog } from "@/components/FileScanModeDialogs";
import { CustomScanDialog } from "@/components/CustomScanDialog";
import { ALL_SCAN_CATEGORIES, type CacheSource, type ScanRecord, type SourceCategory } from "@/services/types";
import { fetchScanHistory } from "@/services/api";
import { sourceBytes } from "@/components/SourceCard";
import { CATEGORY_META, categoryLabel, getVendorLogo, vendorLabel } from "@/lib/vendors";
import { SourceDetail } from "@/views/SourceDetail";
import { showToast } from "@/stores/toastStore";

/** 扫描分类 chips 按设置的展示顺序排列。 */
const SCAN_CATEGORY_CHIPS = [...ALL_SCAN_CATEGORIES].sort(
  (a, b) => CATEGORY_META[a].order - CATEGORY_META[b].order,
);

/** 把毫秒耗时格式化为简短时长（与历史页同款）。 */
function formatDurationMs(ms: number): string {
  if (ms < 60_000) return t("{n} 秒", { n: Math.max(0.1, ms / 1000).toFixed(1) });
  const s = Math.round(ms / 1000);
  return t("{m} 分 {s} 秒", { m: Math.floor(s / 60), s: String(s % 60).padStart(2, "0") });
}

/**
 * 概览（Purrge 式）：磁盘状态卡 → 扫描 CTA 横幅 → 三联 KPI → 上次扫描的大头。
 * 全部数据来自后端 DTO；勾选语义仍由 core 决定，这里只展示与聚合。
 */
export function Dashboard({ onOpenSource: _onOpenSource }: { onOpenSource: (id: string) => void }) {
  const summary = useScanStore((s) => s.summary);
  const state = useScanStore((s) => s.state);
  const startScan = useScanStore((s) => s.startScan);
  const error = useScanStore((s) => s.error);
  const background = useScanStore((s) => s.background);
  const setSummary = useScanStore((s) => s.setSummary);
  const restoreLastScan = useScanStore((s) => s.restoreLastScan);
  const t = useT();
  const settings = useSettingsStore((s) => s.settings);
  const updateSetting = useSettingsStore((s) => s.update);
  const selectRegenerable = useSelectionStore((s) => s.selectRegenerable);
  const [activeSourceId, setActiveSourceId] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  // 过滤用的去抖搜索词：输入框即时回显，排序/过滤按去抖值执行，
  // 避免每敲一个字就对全部来源做一次排序+小写化。
  const [filterQuery, setFilterQuery] = useState("");
  // 头部「重新扫描」下拉的扫描范围模式；选择磁盘走卷选择对话框，自定义走目录选择器。
  const [scanMode, setScanMode] = useState<FileScanMode>("standard");
  const [volumeDialogOpen, setVolumeDialogOpen] = useState(false);
  const [customDialogOpen, setCustomDialogOpen] = useState(false);
  // 待扫描页是默认视图：进入页面先看到它；点「开始扫描」或点历史记录才进入结果视图。
  const [entered, setEntered] = useState(false);
  // 上次扫描历史（后端聚合记录，最新在前）。
  const [scanHistory, setScanHistory] = useState<ScanRecord[]>([]);
  const clearSelection = useSelectionStore((s) => s.clear);
  const selectForTarget = useSelectionStore((s) => s.selectForTarget);
  const [targetGb, setTargetGb] = useState(20);

  useEffect(() => {
    const timer = setTimeout(() => setFilterQuery(query), 120);
    return () => clearTimeout(timer);
  }, [query]);

  const visibleSources = useMemo(() => {
    const needle = filterQuery.trim().toLowerCase();
    const sources = summary?.sources ?? [];
    // 无搜索词时只排序（排序键 sourceBytes 内部已缓存求和结果）。
    if (!needle) return sources.slice().sort((a, b) => sourceBytes(b) - sourceBytes(a));
    // 有搜索词时先过滤再排序，减少排序元素数量。
    return sources
      .filter((source) => `${source.name} ${vendorLabel(source.vendor)} ${categoryLabel(source.category)}`.toLowerCase().includes(needle))
      .sort((a, b) => sourceBytes(b) - sourceBytes(a));
  }, [summary?.sources, filterQuery]);

  // 按目标空间勾选：只取可选 + 可再生项，累加到目标值后进入结果页。
  const applyTarget = () => {
    if (!summary) return;
    const items = summary.sources.flatMap((s) => s.items).map((i) => ({
      id: i.id,
      bytes: i.bytes,
      selectable: i.selectable !== false,
      regenerability: i.regenerability,
    }));
    const ok = selectForTarget(items, targetGb * 1024 * 1024 * 1024);
    if (!ok) {
      showToast(t("目标空间超出可清理范围"), "info");
      return;
    }
    setEntered(true);
  };

  useEffect(() => {
    void fetchScanHistory()
      .then(setScanHistory)
      .catch(() => undefined);
  }, []);

  // 待扫描页没有结果可勾选：清掉上次会话遗留的选择，避免「继续清理」悬浮条误显示。
  useEffect(() => {
    if (!entered) clearSelection();
  }, [entered, clearSelection]);

  // 仅「扫描中 → 完成」时自动进入明细页。点「重新扫描」回到待扫描页时 state 仍是
  // done，不应被立刻拉回结果页；保留手动「查看上次结果」入口。
  const previousScanState = useRef(state);
  useEffect(() => {
    if (previousScanState.current === "scanning" && state === "done" && summary && !entered) {
      setEntered(true);
    }
    previousScanState.current = state;
  }, [state, summary, entered]);

  // 扫描范围（对齐设置「扫描范围」卡）：缓存分类多选，默认取设置 scanCategories，
  // 点击即时同步回设置；至少保留一个分类（与设置页同规则）。
  const scanCategories = settings.scanCategories ?? [];
  const toggleScanCategory = (key: SourceCategory) => {
    const next = scanCategories.includes(key)
      ? scanCategories.filter((c) => c !== key)
      : [...scanCategories, key];
    if (next.length === 0) return;
    updateSetting("scanCategories", next);
  };
  // 目录范围由头部扫描模式下拉维护；空数组 = 用户的磁盘。
  const clearScanRoots = () => updateSetting("scanRoots", []);

  // 下拉选择的扫描范围：标准=用户磁盘；选择磁盘=卷对话框；自定义=追加目录。
  // 范围写入 settings.scanRoots 后复用现有扫描管线（后端按 scanRoots 扫描）。
  const handleScanMode = (mode: FileScanMode) => {
    setScanMode(mode);
    if (mode === "standard") {
      clearScanRoots();
      setEntered(false);
      void startScan();
      return;
    }
    if (mode === "volumes") {
      setVolumeDialogOpen(true);
      return;
    }
    setCustomDialogOpen(true);
  };

  const customScanDialog = (
    <CustomScanDialog
      open={customDialogOpen}
      onClose={() => setCustomDialogOpen(false)}
      onScan={({ prefs, prepare }) => {
        void scanCustomDeepClean(prepare.scanId, prefs)
          .then((next) => {
            setSummary(next);
            setEntered(true);
          })
          .catch((e: unknown) => showToast(String(e), "error"));
      }}
      t={t}
    />
  );

  // 点击最近一条历史：从持久化快照恢复上次扫描结果并进入结果视图。
  const openLastScan = async () => {
    const ok = await restoreLastScan();
    if (ok) setEntered(true);
  };

  // 默认显示待扫描页（即使上次结果已回填）；扫描中仍显示实时进度。
  if (!summary || !entered) {
    if (state === "scanning" && !background) {
      return (
        <div className="flex flex-1 items-center justify-center p-6">
          <div className="w-full max-w-xl">
            <ScanProgressPanel />
          </div>
        </div>
      );
    }
    return (
      <>
      <div className="flex flex-1 flex-col overflow-y-auto">
        {state === "scanning" && background && (
          <div className="mx-5 mt-4">
            <ScanBackgroundBar />
          </div>
        )}

        <div className="mx-5 my-4">
          {/* 首屏先给结论：可回收多少、来自哪里、上次何时扫描。 */}
          <section className="card p-6">
            <div className="flex items-start justify-between gap-4">
              <div className="min-w-0">
                <div className="text-xs text-text-muted">{t("可回收空间")}</div>
                <div className="stat-number mt-1 text-3xl text-accent">
                  {summary ? formatBytes(summary.reclaimableBytes) : "—"}
                </div>
                <div className="mt-1 text-xs text-text-secondary">
                  {summary
                    ? `${t("来自 {n} 个来源", { n: summary.sources.length })} · ${t("上次扫描")} ${formatScanTime(summary.scannedAt)}`
                    : t("扫描后显示可回收空间")}
                </div>
              </div>
              <BrandMark variant="breathe" size={56} title={t("CachePal 吉祥物")} />
            </div>

            <div className="mt-5 flex flex-wrap items-center gap-2">
              <Button
                variant="primary"
                icon={Sparkles}
                onClick={() => {
                  if (scanMode === "custom") {
                    setCustomDialogOpen(true);
                    return;
                  }
                  setEntered(false);
                  void startScan();
                }}
              >
                {t("开始扫描")}
              </Button>
              {summary && (
                <Button variant="secondary" onClick={() => setEntered(true)}>
                  {t("查看上次结果")}
                </Button>
              )}

              {/* 目标空间：按“腾出 N GB”自动勾选可再生项，不改变风险语义。 */}
              <div className="ml-auto flex items-center gap-1.5">
                <span className="text-xs text-text-muted">{t("腾出")}</span>
                <input
                  type="number"
                  min={1}
                  max={4096}
                  value={targetGb}
                  onChange={(e) => setTargetGb(Math.max(1, Math.min(4096, Number(e.target.value) || 1)))}
                  aria-label={t("腾出")}
                  className="tabular h-8 w-14 rounded-md border border-border bg-surface px-2 text-right text-xs outline-none focus:border-accent"
                />
                <span className="text-xs text-text-secondary">GB</span>
                <Button variant="secondary" size="sm" disabled={!summary} onClick={applyTarget}>
                  {t("按目标勾选")}
                </Button>
              </div>
            </div>

            <div className="mt-3 flex flex-wrap gap-x-3 text-2xs text-text-muted">
              <span>{t("只勾选可安全再生的项目")}</span>
              <span>{t("所有删除进废纸篓、可撤销")}</span>
            </div>

            {error && (
              <div className="mt-3 w-full rounded-lg border border-destructive/30 bg-destructive-soft px-3 py-2 text-xs text-destructive">
                {t("扫描失败")}：{error}
              </div>
            )}
          </section>

          {/* 扫描范围：缓存分类 chips，默认取设置 scanCategories，点击同步回设置。 */}
          <section className="card mt-4 p-5">
            <div className="flex flex-col gap-2">
              <span className="text-xs text-text-secondary">{t("扫描范围")}</span>
              <div className="flex flex-wrap gap-1.5">
                {SCAN_CATEGORY_CHIPS.map((key) => {
                  const active = scanCategories.includes(key);
                  return (
                    <button
                      key={key}
                      type="button"
                      aria-pressed={active}
                      onClick={() => toggleScanCategory(key)}
                      className={`focus-ring interactive rounded-full border px-2.5 py-1 text-xs transition-colors ${
                        active
                          ? "border-accent/40 bg-accent-soft font-medium text-accent"
                          : "border-border text-text-secondary hover:bg-surface-2"
                      }`}
                    >
                      {CATEGORY_META[key].label}
                    </button>
                  );
                })}
              </div>
            </div>
          </section>

          {summary && (
            <div className="mt-4">
              <DiskMeterCard summary={summary} />
            </div>
          )}

          {/* 上次扫描：只显示最近一条，点击进入上次扫描结果。 */}
          <div className="mb-2 mt-4 w-full">
            <div className="mb-2 flex items-center gap-1.5 text-xs font-medium text-text-secondary">
              <Clock size={13} className="text-text-muted" />
              {t("上次扫描")}
            </div>
            <div className="card overflow-hidden">
              {scanHistory.length === 0 ? (
                <div className="px-4 py-4 text-center text-xs text-text-muted">{t("暂无扫描记录")}</div>
              ) : (
                <button
                  type="button"
                  onClick={() => void openLastScan()}
                  className="focus-ring interactive flex w-full items-center gap-3 px-4 py-3 text-left hover:bg-surface-2"
                >
                  <div className="min-w-0 flex-1">
                    <div className="text-sm">{formatScanTime(scanHistory[0].startedAt)}</div>
                    <div className="mt-0.5 text-2xs text-text-muted">
                      {t("{n} 个来源", { n: scanHistory[0].sourceCount })} ·{" "}
                      {t("{n} 项", { n: scanHistory[0].itemCount })} · {formatDurationMs(scanHistory[0].durationMs)}
                    </div>
                  </div>
                  <span className="tabular shrink-0 text-sm font-medium">{formatBytes(scanHistory[0].reclaimableBytes)}</span>
                  <ChevronRight size={14} className="shrink-0 text-text-muted" />
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
      {customScanDialog}
      </>
    );
  }


  const activeSource = summary.sources.find((source) => source.id === activeSourceId) ?? visibleSources[0] ?? null;

  /** 只勾选可选且可再生的项（会替换当前整体选择）。 */
  const pickRegenerable = () => {
    selectRegenerable(
      summary.sources
        .flatMap((s) => s.items)
        .filter((i) => i.selectable !== false && i.regenerability === "regenerable"),
    );
  };

  return (
    <>
      <DeepCleanWorkspace summary={summary} sources={visibleSources} activeSource={activeSource} query={query} setQuery={setQuery} onSelect={setActiveSourceId} onBack={() => { setEntered(false); setActiveSourceId(null); }} onRescan={() => { setEntered(false); setActiveSourceId(null); }} scanning={state === "scanning"} onPickRegenerable={pickRegenerable} scanMode={scanMode} onScanMode={handleScanMode} />
      <VolumeScanDialog
        open={volumeDialogOpen}
        onClose={() => setVolumeDialogOpen(false)}
        onConfirm={(roots) => {
          setVolumeDialogOpen(false);
          setScanMode("volumes");
          updateSetting("scanRoots", roots);
          setEntered(false);
          void startScan();
        }}
        t={t}
      />
      {customScanDialog}
    </>
  );
}

function DeepCleanWorkspace({ summary, sources, activeSource, query, setQuery, onSelect, onBack, onRescan, scanning, onPickRegenerable, scanMode, onScanMode }: { summary: NonNullable<ReturnType<typeof useScanStore.getState>["summary"]>; sources: CacheSource[]; activeSource: CacheSource | null; query: string; setQuery: (value: string) => void; onSelect: (id: string) => void; onBack: () => void; onRescan: () => void; scanning: boolean; onPickRegenerable: () => void; scanMode: FileScanMode; onScanMode: (mode: FileScanMode) => void }) {
  const t = useT();
  const selected = useSelectionStore((s) => s.selected);
  const selectedBytes = useMemo(() => summary.sources.reduce((sum, source) => sum + source.items.reduce((bytes, item) => bytes + (selected.has(item.id) ? item.bytes : 0), 0), 0), [summary.sources, selected]);
  return (
    <div className="deep-clean-page flex min-h-0 flex-1 flex-col overflow-hidden">
      <header className="deep-clean-header flex shrink-0 items-center gap-4 border-b border-border px-5 py-3">
        <div className="min-w-0 flex-1">
          {/* 面包屑返回扫描页（待扫描/开始扫描页），交互与 SourceDetail header 一致 */}
          <BreadcrumbBack parent={t("深度清理")} current={summary.disk.label} onBack={onBack} />
          <p className="mt-0.5 text-2xs text-text-muted">{t("扫描到 {n} 个来源", { n: summary.sources.length })}</p>
        </div>
        <div className="deep-clean-disk-chip"><span className="text-sm font-medium">{summary.disk.label}</span><span className="tabular text-xs text-text-muted">{formatBytes(summary.disk.freeBytes)} {t("可用")}</span></div>
        {/* 重新扫描分裂按钮：主按钮按当前范围重扫，下拉可切标准/选择磁盘/自定义清理。 */}
        <ScanModeButton mode={scanMode} onSelect={onScanMode} onScan={onRescan} t={t} primaryLabel={t("重新扫描")} variant="outline" disabled={scanning} />
      </header>
      <div className="deep-clean-body flex min-h-0 flex-1">
        <aside className="deep-clean-sidebar flex w-[280px] shrink-0 flex-col border-r border-border bg-surface-2/40">
          <div className="border-b border-border px-4 py-3"><div className="flex items-center justify-between"><span className="text-sm font-semibold">{t("清理分类")}</span><span className="tabular text-2xs text-text-muted">{formatBytes(summary.reclaimableBytes)}</span></div><div className="relative mt-3"><Search size={13} className="absolute left-2.5 top-1/2 z-10 -translate-y-1/2 text-text-muted" /><input value={query} onChange={(e) => setQuery(e.target.value)} aria-label={t("搜索清理来源")} placeholder={t("搜索清理来源")} className="h-8 w-full rounded-md border border-border bg-surface pl-8 pr-2 text-xs outline-none focus:border-accent" /></div></div>
          <div className="min-h-0 flex-1 overflow-auto p-2">{sources.map((source) => <SourceNavRow key={source.id} source={source} active={source.id === activeSource?.id} onClick={() => onSelect(source.id)} />)}</div>
        </aside>
        <section className="deep-clean-list min-w-0 flex-1 overflow-auto">
          {activeSource ? <SourceDetailContent source={activeSource} onPickRegenerable={onPickRegenerable} /> : <div className="p-5"><DiskMeterCard summary={summary} /><div className="mt-4"><AttributionCard summary={summary} /></div><div className="mt-4"><TrendCard /></div><div className="mt-4"><HealthSummaryCard /></div><div className="mt-4 grid grid-cols-3 gap-3"><div className="card p-4"><div className="text-2xs text-text-muted">{t("可清理空间")}</div><div className="stat-number mt-2 text-2xl text-accent">{formatBytes(summary.reclaimableBytes)}</div></div><div className="card p-4"><div className="text-2xs text-text-muted">{t("扫描来源")}</div><div className="stat-number mt-2 text-2xl">{summary.sources.length}</div></div><div className="card p-4"><div className="text-2xs text-text-muted">{t("当前已选")}</div><div className="stat-number mt-2 text-2xl">{formatBytes(selectedBytes)}</div></div></div></div>}
        </section>
      </div>
    </div>
  );
}

function SourceDetailContent({ source, onPickRegenerable }: { source: CacheSource; onPickRegenerable: () => void }) {
  return <SourceDetail source={source} onBack={() => undefined} embedded onPickRegenerable={onPickRegenerable} />;
}

function SourceNavRow({ source, active, onClick }: { source: CacheSource; active: boolean; onClick: () => void }) {
  const bytes = sourceBytes(source);
  const logo = getVendorLogo(source.vendor);
  return <button type="button" onClick={onClick} className={`deep-clean-category flex w-full items-center gap-3 rounded-lg px-3 py-3 text-left ${active ? "bg-accent-soft" : ""}`}><span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md bg-surface text-accent">{logo ? <img src={logo} alt="" className="h-5 w-5 object-contain" /> : <Package size={17} />}</span><span className="min-w-0 flex-1"><span className="block truncate text-sm font-medium">{source.name}</span><span className="mt-0.5 block truncate text-2xs text-text-muted">{categoryLabel(source.category)} · {formatBytes(bytes)}</span></span><ChevronRight size={14} className="shrink-0 text-text-muted" /></button>;
}
