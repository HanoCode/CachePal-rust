import { VirtualList } from "@/components/VirtualList";
import { useShallow } from "zustand/react/shallow";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  ArrowLeft,
  ArrowRight,
  Check,
  ChevronsRight,
  Folder,
  FolderOpen,
  HardDrive,
  History,
  Home,
  PieChart,
  RefreshCw,
  Search,
  Sparkles,
  Trash2,
  Undo2,
} from "lucide-react";
import { Button } from "@/components/Button";
import { EmptyState } from "@/components/EmptyState";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { AIExplainPanel, type ExplainSubject } from "@/components/AIExplainPanel";
import { AnalysisIntro, ScanModeButton, type FileScanMode } from "@/components/FileScanIntro";
import { CustomScanDialog } from "@/components/CustomScanDialog";
import { Modal } from "@/components/Modal";
import { PageShell } from "@/components/PageShell";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";
import { layoutHierarchical, type HierarchicalTreemapTile, type RemainderSelection } from "@/lib/diskanalysis/treemap";
import { useDiskAnalysisStore } from "@/stores/diskAnalysisStore";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import {
  cancelDiskScan,
  startCustomDiskScan,
  fetchDiskFolders,
  fetchDiskRemainder,
  fetchDiskVolumes,
  revealDiskEntry,
  selectDiskFolder,
  type DiskEntry,
  type DiskFolders,
  type DiskVolume,
} from "@/services/api";
import { Hint } from "@/components/Hint";

// 结果分批渲染（对齐 LargeFilesView 的分批策略，避免一次挂载数千行 DOM）。
const RENDER_BATCH = 200;

// treemap 配色：围绕品牌暖琥珀的低饱和阶梯（禁彩虹、禁红——DESIGN §8）。
const TILE_TINTS = ["18%", "12%", "8%", "5%", "3%"];

/**
 * 把百分比坐标吸附到设备像素并夹在画布内（移植自 CachePal）。
 * 相邻块共用边不会因浮点误差产生缝隙，最外侧色块也不会越界被裁切。
 */
function pixelCoordinate(value: number, limit: number, origin: number): number {
  if (value <= 0) return 0;
  if (value >= limit) return limit;
  const ratio = typeof window === "undefined" ? 1 : window.devicePixelRatio || 1;
  return Math.max(0, Math.min(limit, Math.round((origin + value) * ratio + 1e-7) / ratio - origin));
}

/** 把绝对路径按分隔符拆成 {name, path} 面包屑段。 */
function crumbsOf(root: string, current: string): { name: string; path: string }[] {
  const rel = current.startsWith(root) ? current.slice(root.length) : current;
  const parts = rel.split("/").filter(Boolean);
  const out: { name: string; path: string }[] = [];
  let acc = root.endsWith("/") ? root : `${root}/`;
  for (const p of parts) {
    acc += p;
    out.push({ name: p, path: acc });
    acc += "/";
  }
  return out;
}

/**
 * 磁盘空间分析页（系统维护模块）。布局对齐参考实现：
 * 顶栏「空间分布 | 空间变化」两个标签页 + 右侧范围选择；扫描中显示
 * 当前目录 / 已检查文件 / 已扫描数据 / 已用时间（只读提示 + 取消）；
 * 空间分布为左侧条目列表 + 右侧 treemap（页眉下钻 + 「其他」余量分页）；
 * 空间变化为本地快照两两对比。
 */
export function DiskAnalysisView() {
  const t = useT();
  const showToast = useToastStore((s) => s.show);
  const store = useDiskAnalysisStore(useShallow((s) => ({ canGoBack: s.canGoBack, canGoForward: s.canGoForward, deleteEntries: s.deleteEntries, drillDown: s.drillDown, drillDownQuick: s.drillDownQuick, error: s.error, goBack: s.goBack, goForward: s.goForward, goHome: s.goHome, lastDeleteTaskId: s.lastDeleteTaskId, loadSnapshots: s.loadSnapshots, navigate: s.navigate, phase: s.phase, result: s.result, root: s.root, scope: s.scope, setScope: s.setScope, setTab: s.setTab, startScan: s.startScan, tab: s.tab, undoDelete: s.undoDelete })));
  const settingsDiskEnabled = useSettingsStore((s) => s.settings.sysmaintDisk === true);

  const [volumes, setVolumes] = useState<DiskVolume[]>([]);
  const [folders, setFolders] = useState<DiskFolders | null>(null);
  const [scopeOpen, setScopeOpen] = useState(false);
  const scopeBtnRef = useRef<HTMLButtonElement>(null);
  const scopeListRef = useRef<HTMLDivElement>(null);
  const [scopePos, setScopePos] = useState<{ top: number; left: number; width: number } | null>(null);
  const [scanMode, setScanMode] = useState<FileScanMode>("standard");
  const [customDialogOpen, setCustomDialogOpen] = useState(false);
  const [depth, setDepth] = useState(4);
  const [renderCount, setRenderCount] = useState(RENDER_BATCH);
  const [confirmTrash, setConfirmTrash] = useState<DiskEntry | null>(null);
  const [trashBusy, setTrashBusy] = useState(false);
  const [remainder, setRemainder] = useState<(RemainderSelection & { page: DiskEntry[]; total: number; offset: number }) | null>(null);
  const [explain, setExplain] = useState<ExplainSubject | null>(null);

  const treemapRef = useRef<HTMLDivElement | null>(null);
  const [viewport, setViewport] = useState({ width: 0, height: 0 });

  // 范围弹层与 Select 共用同一套定位/关闭逻辑：Portal 挂 body，避免被父容器裁切。
  const repositionScope = useCallback(() => {
    const btn = scopeBtnRef.current;
    const list = scopeListRef.current;
    if (!btn || !list) return;
    const r = btn.getBoundingClientRect();
    const gap = 4;
    const margin = 8;
    const h = list.offsetHeight;
    const width = Math.max(r.width, list.offsetWidth);
    const top = r.bottom + gap + h + margin <= window.innerHeight
      ? r.bottom + gap
      : Math.max(margin, r.top - gap - h);
    const left = Math.max(margin, Math.min(r.right - width, window.innerWidth - width - margin));
    setScopePos({ top, left, width });
  }, []);

  useLayoutEffect(() => {
    if (!scopeOpen) {
      setScopePos(null);
      return;
    }
    repositionScope();
    window.addEventListener("resize", repositionScope);
    window.addEventListener("scroll", repositionScope, true);
    return () => {
      window.removeEventListener("resize", repositionScope);
      window.removeEventListener("scroll", repositionScope, true);
    };
  }, [scopeOpen, repositionScope]);

  useEffect(() => {
    if (!scopeOpen) return;
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (!scopeBtnRef.current?.contains(target) && !scopeListRef.current?.contains(target)) setScopeOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setScopeOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [scopeOpen]);

  // 扫描事件订阅在 App 层常驻：切菜单后本视图卸载，进度与结果仍需继续更新。

  // 范围选择数据源：卷 + 标准文件夹 + 最近分析。
  useEffect(() => {
    void fetchDiskVolumes().then((v) => setVolumes(v.volumes ?? []));
    void fetchDiskFolders().then(setFolders);
  }, []);

  // treemap 视口尺寸。
  useEffect(() => {
    const el = treemapRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      setViewport({ width: el.clientWidth, height: el.clientHeight });
    });
    ro.observe(el);
    setViewport({ width: el.clientWidth, height: el.clientHeight });
    return () => ro.disconnect();
  }, [store.tab, store.phase]);

  // 空间变化页：随根路径加载快照列表。
  useEffect(() => {
    if (store.tab === "changes" && store.scope) {
      void store.loadSnapshots(store.scope);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [store.tab, store.scope]);

  const result = store.result;
  const scanning = store.phase === "scanning";

  const tiles = useMemo(() => {
    if (!result || store.tab !== "distribution") return [] as HierarchicalTreemapTile[];
    const roots = result.directoryHierarchy ? [result.directoryHierarchy] : [];
    return layoutHierarchical(result.entries, roots, result.totalBytes, result.totalEntryCount, result.root, depth, viewport);
  }, [result, depth, viewport, store.tab]);

  const startScan = useCallback(
    (root: string) => {
      if (!root) return;
      setRenderCount(RENDER_BATCH);
      void store.startScan(root);
    },
    [store],
  );

  /** 三种扫描模式：默认主目录 / 打开范围选择器挑磁盘 / 自选文件夹。 */
  const selectMode = useCallback(
    (mode: FileScanMode) => {
      setScanMode(mode);
      if (mode === "standard") {
        const home = store.scope || folders?.home || "";
        store.setScope(home);
        startScan(home);
      } else if (mode === "volumes") {
        setScopeOpen(true);
      } else {
        setCustomDialogOpen(true);
      }
    },
    [folders, store, startScan],
  );

  const openRemainder = useCallback(
    async (sel: RemainderSelection) => {
      const page = await fetchDiskRemainder(result?.scanId ?? "", 0, 200);
      setRemainder({ ...sel, page: page.entries, total: page.total, offset: 0 });
    },
    [result],
  );

  const loadMoreRemainder = useCallback(async () => {
    if (!remainder) return;
    const next = remainder.offset + remainder.page.length;
    const page = await fetchDiskRemainder(result?.scanId ?? "", next, 200);
    // 追加而非替换：已加载的条目保留，只append下一页（去重防止后端重发）。
    setRemainder({
      ...remainder,
      page: [...remainder.page, ...page.entries],
      total: page.total,
      offset: next,
    });
  }, [remainder, result]);

  const runTrash = useCallback(
    async (entry: DiskEntry) => {
      setTrashBusy(true);
      try {
        const taskId = await store.deleteEntries([entry.path]);
        setConfirmTrash(null);
        if (taskId) {
          showToast(t("已移入废纸篓，重新分析后更新大小"), "success");
        }
      } finally {
        setTrashBusy(false);
      }
    },
    [store, showToast, t],
  );

  const undoTrash = useCallback(async () => {
    const ok = await store.undoDelete();
    showToast(ok ? t("已从废纸篓恢复") : t("恢复失败"), ok ? "success" : "error");
    // 恢复后重新分析当前路径，恢复权威大小。
    if (ok && result) void store.startScan(result.root, { silent: true });
  }, [store, result, showToast, t]);

  const reveal = useCallback(
    async (path: string) => {
      const err = await revealDiskEntry(path);
      if (err) showToast(err, "error");
    },
    [showToast],
  );

  // 快速下钻提示：为 true 表示当前视图来自系统索引，只覆盖已索引文件。
  const [quickHint, setQuickHint] = useState(false);

  /**
   * 下钻统一入口。默认走快速路径（只展开直接子项），索引不可用时
   * store 会自动回退完整逐层测量；随后用一个明确提示告知用户
   * 「这是快速结果，可能不完整」，不把估计当事实。
   */
  const drill = useCallback(
    async (path: string) => {
      setRemainder(null);
      setRenderCount(RENDER_BATCH);
      const quick = await store.drillDownQuick(path);
      setQuickHint(quick);
    },
    [store],
  );

  // ── 开关兜底（侧栏入口本身已随 sysmaintDisk 隐藏）──────────────────────────
  if (!settingsDiskEnabled) {
    return (
      <PageShell title={t("磁盘空间分析")}>
        <EmptyState
          title={t("磁盘空间分析未启用")}
          description={t("在设置的「系统维护」分区开启后可用")}
          actionLabel={t("打开设置")}
          onAction={() => showToast(t("请先在设置中开启磁盘空间分析"), "info")}
          icon={PieChart}
        />
      </PageShell>
    );
  }

  const crumbs = result ? crumbsOf(store.root || result.root, result.root) : [];

  const scopeLabel = (() => {
    if (!store.scope) return t("选择分析范围");
    const vol = volumes.find((v) => v.mountPoint === store.scope);
    if (vol) return vol.name;
    return store.scope;
  })();

  return (
    <PageShell
      title={t("磁盘空间分析")}
      subtitle={store.phase === "done" && result ? t("共 {total}，{count} 个条目", { total: formatBytes(result.totalBytes), count: String(result.totalEntryCount) }) : undefined}
      actions={
        <div className="flex items-center gap-2">
          {/* 范围选择：卷 / 标准文件夹 / 最近分析 / 自选文件夹。 */}
          <Button ref={scopeBtnRef} variant="secondary" icon={HardDrive} onClick={() => setScopeOpen((v) => !v)} aria-haspopup="menu" aria-expanded={scopeOpen}>
            <span className="max-w-56 truncate">{scopeLabel}</span>
          </Button>
          {scopeOpen &&
            createPortal(
              <div
                ref={scopeListRef}
                role="menu"
                className="dialog-surface fixed z-[60] max-h-96 overflow-auto rounded-lg border border-border bg-surface p-1"
                style={{
                  boxShadow: "var(--shadow-pop)",
                  top: scopePos?.top ?? -9999,
                  left: scopePos?.left ?? -9999,
                  width: scopePos?.width ?? 288,
                }}
              >
                <ScopeSection label={t("磁盘")}>
                  {volumes.map((v) => (
                    <ScopeItem
                      key={v.mountPoint}
                      label={v.name}
                      hint={`${formatBytes(v.usedBytes)} / ${formatBytes(v.totalBytes)}`}
                      active={store.scope === v.mountPoint}
                      onClick={() => {
                        setScopeOpen(false);
                        store.setScope(v.mountPoint);
                        startScan(v.mountPoint);
                      }}
                    />
                  ))}
                </ScopeSection>
                {folders && folders.folders.length > 0 && (
                  <ScopeSection label={t("常用位置")}>
                    {folders.folders.map((f) => (
                      <ScopeItem
                        key={f}
                        label={f === folders.home ? t("主目录") : f.split("/").pop() || f}
                        hint={f}
                        active={store.scope === f}
                        onClick={() => {
                          setScopeOpen(false);
                          store.setScope(f);
                          startScan(f);
                        }}
                      />
                    ))}
                  </ScopeSection>
                )}
                {folders && folders.recent.length > 0 && (
                  <ScopeSection label={t("最近分析")}>
                    {folders.recent.slice(0, 5).map((f) => (
                      <ScopeItem
                        key={f}
                        label={f}
                        active={store.scope === f}
                        onClick={() => {
                          setScopeOpen(false);
                          store.setScope(f);
                          startScan(f);
                        }}
                      />
                    ))}
                  </ScopeSection>
                )}
                <ScopeSection label="">
                  <ScopeItem
                    label={t("选择文件夹…")}
                    onClick={async () => {
                      setScopeOpen(false);
                      const dir = await selectDiskFolder();
                      if (dir) {
                        store.setScope(dir);
                        startScan(dir);
                      }
                    }}
                  />
                </ScopeSection>
              </div>,
              document.body
            )}
          {/* 空态时主按钮由 AnalysisIntro 承担（带扫描模式选择），避免顶部出现重复的禁用按钮 */}
          {!(store.phase === "idle" && !result) &&
            (store.phase === "done" ? (
              <Button variant="primary" icon={RefreshCw} onClick={() => startScan(result?.root ?? store.scope)}>
                {t("重新分析")}
              </Button>
            ) : (
              <Button variant="primary" icon={Search} disabled={!store.scope || scanning} onClick={() => startScan(store.scope)}>
                {t("开始分析")}
              </Button>
            ))}
        </div>
      }
      footer={
        store.lastDeleteTaskId ? (
          <div className="flex items-center justify-between gap-3">
            <span className="text-sm text-text-secondary">{t("已移入废纸篓，可撤销")}</span>
            <Button variant="secondary" icon={Undo2} onClick={() => void undoTrash()}>
              {t("撤销")}
            </Button>
          </div>
        ) : undefined
      }
      overlay={
        scanning ? (
          <ScanOverlay onCancel={() => void cancelDiskScan()} />
        ) : undefined
      }
    >
      {/* 标签页：空间分布 | 空间变化。 */}
      <div className="mb-4 flex items-center gap-1 border-b border-border">
        <TabButton active={store.tab === "distribution"} onClick={() => store.setTab("distribution")}>
          {t("空间分布")}
        </TabButton>
        <TabButton active={store.tab === "changes"} onClick={() => store.setTab("changes")}>
          {t("空间变化")}
        </TabButton>
      </div>

      {store.tab === "changes" ? (
        <ChangesTab />
      ) : store.phase === "idle" && !result ? (
        <AnalysisIntro
          kind="disk"
          title={t("查看磁盘空间分布")}
          description={t("选择磁盘或文件夹开始分析，了解空间都去哪了、哪些可以安全清理")}
          action={
            <ScanModeButton
              mode={scanMode}
              onSelect={selectMode}
              onScan={() => (scanMode === "custom" ? setCustomDialogOpen(true) : startScan(store.scope || folders?.home || ""))}
              t={t}
              primaryLabel={t("开始分析")}
              disabled={scanning}
              descriptions={{
                standard: "分析用户主目录的空间占用分布",
                volumes: "选择磁盘或卷，查看空间都去哪了",
                custom: "指定文件夹，查看空间分布与可清理项",
              }}
            />
          }
        />
      ) : store.phase === "error" && !result ? (
        <EmptyState title={t("分析失败")} description={store.error ?? ""} actionLabel={t("重试")} onAction={() => startScan(store.scope)} icon={PieChart} />
      ) : result ? (
        <div className="flex min-h-0 flex-1 flex-col gap-3">
          {/* 工具栏：后退/前进/返回起点 + 面包屑 + 层数。 */}
          <div className="flex items-center gap-1.5">
            <Button variant="ghost" icon={ArrowLeft} disabled={!store.canGoBack()} onClick={() => void store.goBack()} aria-label={t("后退")} />
            <Button variant="ghost" icon={ArrowRight} disabled={!store.canGoForward()} onClick={() => void store.goForward()} aria-label={t("前进")} />
            <Button variant="ghost" icon={Home} disabled={!store.root || result.root === store.root} onClick={() => void store.goHome()} aria-label={t("返回本次分析起点")} />
            <nav className="flex min-w-0 flex-1 items-center gap-0.5 overflow-hidden text-sm" aria-label={t("路径")}>
              <button type="button" className="focus-ring interactive truncate rounded px-1.5 py-0.5 text-text-secondary hover:bg-surface-2 hover:text-text" onClick={() => void store.navigate(store.root)}>
                {t("起点")}
              </button>
              {crumbs.map((c) => (
                <span key={c.path} className="flex min-w-0 items-center">
                  <ChevronsRight size={12} className="shrink-0 text-text-muted" />
                  <button
                    type="button"
                    className="focus-ring interactive truncate rounded px-1.5 py-0.5 text-text-secondary hover:bg-surface-2 hover:text-text"
                    onClick={() => void store.navigate(c.path)}
                  >
                    {c.name}
                  </button>
                </span>
              ))}
            </nav>
          </div>

          <AIAnalysisCard
            mode="result"
            domain="disk-analysis"
            scanResult={result}
            compact
            onAdvice={(advice) => {
              // 查看/导航：把建议里的条目名解析回磁盘条目，导航到其路径；
              // 名字可能匹配不到（快照只送 name，不送 path），匹配不到时导航到起点。
              if (advice.action === "show_details" || advice.action === "navigate_to") {
                const target = result.entries.find((e) => e.name === advice.target);
                void (target ? store.navigate(target.path) : store.navigate(store.root));
              } else if (advice.action === "run_scan") {
                void startScan(result.root || store.root);
              } else if (advice.action === "apply_optimization") {
                void store.goHome();
              }
            }}
          />

          {/* 双栏：左条目列表 + 右 treemap。比例对齐 CachePal（列表 32%，图表占余量）。 */}
          <div className="grid min-h-0 flex-1 grid-cols-[minmax(300px,32%)_minmax(0,1fr)] gap-3">
            <section className="flex min-h-0 flex-col overflow-hidden rounded-xl border border-border bg-surface" aria-label={t("条目列表")}>
              <header className="flex items-center gap-2 border-b border-border px-3 py-2 text-xs text-text-muted">
                <span className="flex-1">{t("名称")}</span>
                <span className="w-20 text-right">{t("大小")}</span>
                <span className="w-16 text-right">{t("文件数")}</span>
                <span className="w-40 text-right">{t("最近修改")}</span>
                <span className="w-16" />
              </header>
              <div className="min-h-0 flex-1 overflow-auto">
                {result.entries.slice(0, renderCount).map((e) => (
                  <EntryRow
                    key={e.path}
                    entry={e}
                    total={result.totalBytes}
                    onOpen={() => (e.isDir ? void drill(e.path) : void reveal(e.path))}
                    onReveal={() => void reveal(e.path)}
                    onExplain={() => setExplain({
                      title: e.name,
                      facts: { name: e.name, sizeBytes: e.bytes, itemCount: e.fileCount, isDir: e.isDir, modifiedAt: e.modifiedAt },
                    })}
                    onTrash={() => setConfirmTrash(e)}
                  />
                ))}
                {result.entries.length > renderCount && (
                  <div className="p-2 text-center">
                    <Button variant="secondary" onClick={() => setRenderCount((n) => n + RENDER_BATCH)}>
                      {t("加载更多")}（{result.entries.length - renderCount}）
                    </Button>
                  </div>
                )}
                {result.remainderCount > 0 && (
                  <button
                    type="button"
                    className="focus-ring interactive flex w-full items-center gap-2 border-t border-border px-3 py-2.5 text-left text-sm text-text-secondary hover:bg-surface-2"
                    onClick={() => {
                      const visible = result.entries.map((e) => e.path);
                      void openRemainder({ parentPath: result.root, bytes: 0, visiblePaths: visible });
                    }}
                  >
                    <FolderOpen size={15} className="text-text-muted" />
                    {t("其他隐藏条目")}
                    <span className="tabular text-xs text-text-muted">{result.remainderCount}</span>
                  </button>
                )}
              </div>
            </section>

            <section className="flex min-h-0 min-w-0 flex-col overflow-hidden rounded-xl border border-border bg-surface" aria-label={t("空间分布图")}>
              {/* 摘要栏：对齐 CachePal visual pane，把量级放在图表上方而非广告位。 */}
              <header className="flex shrink-0 items-center justify-between gap-2 border-b border-border px-3 py-2">
                <div className="flex min-w-0 items-baseline gap-2 text-xs text-text-secondary">
                  <strong className="truncate text-sm font-semibold tabular text-text">{formatBytes(result.totalBytes)}</strong>
                  <span className="truncate">{t("磁盘占用")}</span>
                  <span className="hidden text-text-muted sm:inline">·</span>
                  <span className="hidden truncate text-text-muted sm:inline">
                    {result.entries.filter((e) => e.isDir).length} {t("个目录")}
                  </span>
                </div>
                <div className="flex shrink-0 items-center gap-1" role="group" aria-label={t("图表层数")}>
                  <span className="mr-1 hidden text-2xs text-text-muted sm:inline">{t("层数")}</span>
                  {[2, 3, 4, 5, 6].map((d) => (
                    <button
                      key={d}
                      type="button"
                      onClick={() => setDepth(d)}
                      className={`focus-ring interactive rounded px-2 py-0.5 text-xs tabular ${depth === d ? "bg-accent-soft font-medium text-accent" : "text-text-secondary hover:bg-surface-2"}`}
                      aria-label={`${d} ${t("层")}`}
                    >
                      {d}
                    </button>
                  ))}
                </div>
              </header>
              {/* 画布：ResizeObserver 量的是这里，tile 百分比以此为准，避免 header 高度挤占导致越界。 */}
              <div ref={treemapRef} className="relative min-h-0 flex-1 overflow-hidden bg-surface">
                {tiles.length === 0 && <div className="flex h-full items-center justify-center text-sm text-text-muted">{t("暂无可显示的数据")}</div>}
                {tiles.map((tile) => (
                  <TreemapTileView key={tile.key} tile={tile} viewport={viewport} onDrill={(p) => void drill(p)} onRemainder={(sel) => void openRemainder(sel)} />
                ))}
              </div>
            </section>
          </div>

          {quickHint && (
            <p className="text-xs text-redownload">
              {t("快速结果：只统计系统索引已收录的文件，未索引的位置可能偏小。需要精确大小时请用「重新扫描」。")}
            </p>
          )}
          {result.coverage.permissionDenied + result.coverage.readErrors + result.coverage.linkOrMount > 0 && (
            <p className="text-xs text-text-muted">
              {t("部分内容未能扫描：拒绝访问 {a}，读取失败 {b}，链接或挂载点 {c}", {
                a: String(result.coverage.permissionDenied),
                b: String(result.coverage.readErrors),
                c: String(result.coverage.linkOrMount),
              })}
            </p>
          )}
        </div>
      ) : null}

      {/* 移入废纸篓确认。 */}
      <Modal open={confirmTrash !== null} onClose={() => setConfirmTrash(null)} label={t("移到废纸篓")}>
        <div className="flex flex-col gap-4">
          <div>
            <h2 className="text-lg font-semibold">{t("移到废纸篓？")}</h2>
            <p className="mt-1 text-sm text-text-secondary">
              {t("「{name}」将移入系统废纸篓，可随时放回原位置。不会直接删除。", { name: confirmTrash?.name ?? "" })}
            </p>
          </div>
          <div className="flex justify-end gap-2">
            <Button variant="secondary" onClick={() => setConfirmTrash(null)}>
              {t("取消")}
            </Button>
            <Button variant="primary" icon={Trash2} disabled={trashBusy} onClick={() => confirmTrash && void runTrash(confirmTrash)}>
              {t("移到废纸篓")}
            </Button>
          </div>
        </div>
      </Modal>

      {/* 「其他」余量分页对话框。 */}
      <Modal open={remainder !== null} onClose={() => setRemainder(null)} label={t("其他条目")} width={560}>
        <div className="flex flex-col gap-3">
          <h2 className="text-lg font-semibold">{t("其他条目")}</h2>
          <div className="max-h-96 overflow-auto">
            <VirtualList items={remainder?.page ?? []} itemKey={(e) => e.path} label={t("其他条目")} estimateSize={48} maxHeight={384} renderItem={(e) => (
              <EntryRow
                key={e.path}
                entry={e}
                total={result?.totalBytes ?? 0}
                onOpen={() => {
                  setRemainder(null);
                  if (e.isDir) void drill(e.path);
                  else void reveal(e.path);
                }}
                onReveal={() => void reveal(e.path)}
                onExplain={() => setExplain({
                  title: e.name,
                  facts: { name: e.name, sizeBytes: e.bytes, itemCount: e.fileCount, isDir: e.isDir, modifiedAt: e.modifiedAt },
                })}
                onTrash={() => {
                  setRemainder(null);
                  setConfirmTrash(e);
                }}
              />
            )} />
            {remainder && remainder.page.length === 0 && <p className="py-6 text-center text-sm text-text-muted">{t("没有更多条目")}</p>}
          </div>
          <div className="flex items-center justify-between">
            <span className="text-xs text-text-muted">
              {remainder ? `${remainder.offset + remainder.page.length} / ${remainder.total}` : ""}
            </span>
            <Button variant="secondary" disabled={!remainder || remainder.offset + remainder.page.length >= remainder.total} onClick={() => void loadMoreRemainder()}>
              {t("加载更多")}
            </Button>
          </div>
        </div>
      </Modal>
      <CustomScanDialog
        open={customDialogOpen}
        onClose={() => setCustomDialogOpen(false)}
        onScan={({ prefs, prepare }) => {
          const root = (prepare.roots ?? [])[0] ?? "";
          if (!root) {
            showToast(t("规则没有匹配的扫描目录"), "info");
            return;
          }
          void startCustomDiskScan(prepare.scanId, prefs).then((taskId) => {
            if (!taskId) {
              showToast(t("磁盘空间分析未启用"), "error");
              return;
            }
            store.setScope(root);
            void store.startScan(root, { taskId });
            setRenderCount(RENDER_BATCH);
          });
        }}
        t={t}
      />
      {explain && <AIExplainPanel subject={explain} onClose={() => setExplain(null)} />}
    </PageShell>
  );
}

/* ── 扫描中覆盖态（对齐截图：正在扫描文件夹… + 统计行 + 取消）────────────── */

function ScanOverlay({ onCancel }: { onCancel: () => void }) {
  const t = useT();
  const progress = useDiskAnalysisStore((s) => s.progress);
  const seconds = Math.max(1, Math.round((progress?.elapsedMs ?? 0) / 1000));

  // 速度只由后端真实字段算出。全盘扫描在遍历完之前无法知道总条目数，
  // 因此这里不显示「预计剩余时间」——编出来的数字只会误导用户。
  const scanSpeed = useMemo(() => {
    if (!progress || !progress.filesScanned) return null;
    return Math.round(progress.filesScanned / seconds);
  }, [progress, seconds]);
  
  return (
    <div className="absolute inset-0 z-20 flex items-center justify-center bg-surface/80 backdrop-blur-sm">
      <div className="flex w-full max-w-xl flex-col items-center gap-5 px-8 text-center">
        <div className="grid h-24 w-32 place-items-center rounded-2xl bg-accent-soft">
          <PieChart size={40} className="text-accent" />
        </div>
        <h2 className="text-lg font-semibold">{t("正在扫描文件夹…")}</h2>
        <div className="flex w-full items-center gap-2 text-sm text-text-secondary">
          <Folder size={15} className="shrink-0 text-text-muted" />
          <Hint content={progress?.currentPath}><span className="truncate tabular">
            {progress?.currentPath || "…"}
          </span></Hint>
        </div>
        <div className="h-1 w-full overflow-hidden rounded-full bg-surface-2">
          <div className="h-full w-1/3 animate-pulse rounded-full bg-accent" />
        </div>
        <dl className="flex flex-wrap items-center justify-center gap-x-6 gap-y-2 text-sm">
          <div className="flex items-center gap-1.5">
            <dt className="text-text-secondary">{t("已检查文件")}</dt>
            <dd className="font-semibold tabular">{(progress?.filesScanned ?? 0).toLocaleString()}</dd>
          </div>
          <div className="flex items-center gap-1.5">
            <dt className="text-text-secondary">{t("已扫描数据")}</dt>
            <dd className="font-semibold tabular">{formatBytes(progress?.bytesScanned ?? 0)}</dd>
          </div>
          <div className="flex items-center gap-1.5">
            <dt className="text-text-secondary">{t("已用时间")}</dt>
            <dd className="font-semibold tabular">{seconds} {t("秒")}</dd>
          </div>
          {scanSpeed && (
            <div className="flex items-center gap-1.5">
              <dt className="text-text-secondary">{t("速度")}</dt>
              <dd className="font-semibold tabular">{scanSpeed.toLocaleString()} {t("文件/秒")}</dd>
            </div>
          )}
        </dl>
        <p className="text-xs text-text-muted">{t("扫描只读取文件信息，取消不会删除或修改任何内容")}</p>
        <Button variant="secondary" onClick={onCancel}>
          {t("取消")}
        </Button>
      </div>
    </div>
  );
}

/* ── 空间变化标签页：快照列表 + 两两对比 ──────────────────────────────────── */

function ChangesTab() {
  const t = useT();
  const showToast = useToastStore((s) => s.show);
  const { snapshots, snapshotsRoot, diff, diffLoading, scope } = useDiskAnalysisStore(useShallow((s) => ({ snapshots: s.snapshots, snapshotsRoot: s.snapshotsRoot, diff: s.diff, diffLoading: s.diffLoading, scope: s.scope })));
  const compareSnapshots = useDiskAnalysisStore((s) => s.compareSnapshots);
  const [picked, setPicked] = useState<string[]>([]);

  const toggle = (id: string) => {
    setPicked((prev) => {
      if (prev.includes(id)) return prev.filter((x) => x !== id);
      if (prev.length >= 2) return [prev[1], id];
      return [...prev, id];
    });
  };

  if (snapshots.length < 2) {
    return (
      <AnalysisIntro
        kind="changes"
        title={t("暂无可对比的快照")}
        description={t("每次分析会自动保存快照；对同一路径至少分析两次后，可在此对比空间变化")}
        action={
          <Button variant="primary" onClick={() => showToast(t("先在「空间分布」完成两次分析"), "info")}>
            {t("知道了")}
          </Button>
        }
      />
    );
  }

  if (diff) {
    return (
      <div className="flex flex-col gap-4">
        <div className="flex items-center justify-between gap-3">
          <div className="text-sm">
            <span className="tabular text-text-secondary">{formatTime(diff.scannedAtA)}</span>
            <span className="mx-2 text-text-muted">→</span>
            <span className="tabular text-text">{formatTime(diff.scannedAtB)}</span>
            <span className={`mx-3 font-semibold tabular ${diff.totalDeltaBytes >= 0 ? "text-text" : "text-text-muted"}`}>
              {diff.totalDeltaBytes >= 0 ? "+" : "−"}
              {formatBytes(Math.abs(diff.totalDeltaBytes))}
            </span>
          </div>
          <Button variant="secondary" onClick={() => setPicked([])}>
            {t("返回快照列表")}
          </Button>
        </div>
        {diff.truncated && <p className="text-xs text-text-muted">{t("快照超出目录记录上限，对比结果不完整")}</p>}
        <div className="overflow-hidden rounded-xl border border-border bg-surface">
          <header className="flex items-center gap-2 border-b border-border px-3 py-2 text-xs text-text-muted">
            <span className="flex-1">{t("目录")}</span>
            <span className="w-24 text-right">{t("变化量")}</span>
            <span className="w-24 text-right">{t("上次")}</span>
            <span className="w-24 text-right">{t("本次")}</span>
            <span className="w-20 text-right">{t("文件数")}</span>
          </header>
          <div className="max-h-[60vh] overflow-auto">
            {diff.dirs.map((d) => (
              <div key={d.path} className="flex items-center gap-2 px-3 py-2 text-sm odd:bg-surface-2/40">
                <Hint content={d.path}><span className="min-w-0 flex-1 truncate">
                  {d.added ? <Badge>{t("新增")}</Badge> : d.removed ? <Badge>{t("已删除")}</Badge> : null}
                  <span className="ml-1">{d.path.replace(snapshotsRoot || diff.root, "") || d.path}</span>
                </span></Hint>
                <span className={`w-24 text-right tabular ${d.deltaBytes === 0 ? "text-text-muted" : ""}`}>
                  {d.deltaBytes >= 0 ? "+" : "−"}
                  {formatBytes(Math.abs(d.deltaBytes))}
                </span>
                <span className="w-24 text-right tabular text-text-secondary">{d.removed ? "—" : formatBytes(d.bytesA)}</span>
                <span className="w-24 text-right tabular text-text-secondary">{d.added ? "—" : formatBytes(d.bytesB)}</span>
                <span className="w-20 text-right tabular text-text-secondary">{d.filesB - d.filesA >= 0 ? "+" : "−"}{Math.abs(d.filesB - d.filesA)}</span>
              </div>
            ))}
            {diff.dirs.length === 0 && <p className="py-8 text-center text-sm text-text-muted">{t("两次分析之间没有目录级变化")}</p>}
          </div>
        </div>
        <p className="text-xs text-text-muted">
          {t("变化 {changed}，新增 {added}，已删除 {removed}", {
            changed: String(diff.changedCount),
            added: String(diff.addedCount),
            removed: String(diff.removedCount),
          })}
        </p>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm text-text-secondary">
        {t("勾选两份快照进行对比（基线 → 当前）")} · {scope}
      </p>
      <div className="overflow-hidden rounded-xl border border-border bg-surface">
        <header className="flex items-center gap-2 border-b border-border px-3 py-2 text-xs text-text-muted">
          <span className="w-8" />
          <span className="flex-1">{t("分析时间")}</span>
          <span className="w-28 text-right">{t("总大小")}</span>
          <span className="w-24 text-right">{t("条目数")}</span>
          <span className="w-16" />
        </header>
        <div>
          {snapshots.map((s, i) => (
            <div key={s.id} className="flex items-center gap-2 px-3 py-2.5 text-sm odd:bg-surface-2/40">
              <input
                type="checkbox"
                className="ml-1 h-4 w-8 accent-[var(--accent)]"
                checked={picked.includes(s.id)}
                onChange={() => toggle(s.id)}
                aria-label={`${t("选择快照")} ${i + 1}`}
              />
              <span className="min-w-0 flex-1 truncate">
                <span className="tabular">{formatTime(s.scannedAt)}</span>
                {i === 0 && <span className="ml-2 text-xs text-text-muted">{t("最新")}</span>}
                {s.truncated && <span className="ml-2 text-xs text-text-muted">{t("不完整")}</span>}
              </span>
              <span className="w-28 text-right tabular">{formatBytes(s.totalBytes)}</span>
              <span className="w-24 text-right tabular text-text-secondary">{s.totalEntryCount.toLocaleString()}</span>
              <span className="w-16" />
            </div>
          ))}
        </div>
      </div>
      <div className="flex justify-end">
        <Button
          variant="primary"
          icon={History}
          disabled={picked.length !== 2 || diffLoading}
          onClick={() => void compareSnapshots(snapshotsRoot, picked[1], picked[0])}
        >
          {diffLoading ? t("正在对比…") : t("对比所选快照")}
        </Button>
      </div>
    </div>
  );
}

/* ── 小组件 ───────────────────────────────────────────────────────────────── */

function TabButton({ active, onClick, children }: { active: boolean; onClick: () => void; children: React.ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`focus-ring interactive -mb-px rounded-t-lg border-b-2 px-3 py-2 text-sm ${
        active ? "border-accent font-medium text-accent" : "border-transparent text-text-secondary hover:text-text"
      }`}
    >
      {children}
    </button>
  );
}

function ScopeSection({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="py-1">
      {label && <div className="px-3 py-1 text-2xs text-text-muted">{label}</div>}
      {children}
    </div>
  );
}

function ScopeItem({ label, hint, active, onClick }: { label: string; hint?: string; active?: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      role="menuitem"
      onClick={onClick}
      className={`focus-ring interactive flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-sm ${
        active ? "bg-accent-soft text-accent" : "hover:bg-surface-2"
      }`}
    >
      <span className="min-w-0 flex-1 truncate">{label}</span>
      {hint && <Hint content={hint}><span className="max-w-28 truncate text-xs text-text-muted">{hint}</span></Hint>}
      {active && <Check size={14} className="shrink-0 text-accent" />}
    </button>
  );
}

function EntryRow({
  entry,
  total,
  onOpen,
  onReveal,
  onExplain,
  onTrash,
}: {
  entry: DiskEntry;
  total: number;
  onOpen: () => void;
  onReveal: () => void;
  onExplain: () => void;
  onTrash: () => void;
}) {
  const t = useT();
  const share = total > 0 ? (entry.bytes / total) * 100 : 0;
  return (
    <div className="group flex items-center gap-2 px-3 py-2 text-sm hover:bg-surface-2/60">
      <button type="button" onClick={onOpen} className="focus-ring interactive flex min-w-0 flex-1 items-center gap-2 rounded text-left">
        {entry.isDir ? <Folder size={15} className="shrink-0 text-accent" /> : <span className="w-[15px] shrink-0" />}
        <span className="truncate">{entry.name}</span>
      </button>
      <Hint content={String(entry.bytes)}><span className="w-20 shrink-0 text-right tabular text-text-secondary">
        {formatBytes(entry.bytes)}
      </span></Hint>
      <span className="w-16 shrink-0 text-right tabular text-text-muted">{entry.isDir ? entry.fileCount.toLocaleString() : "—"}</span>
      <span className="w-40 shrink-0 text-right text-xs text-text-muted">
        {entry.modifiedAt > 0 ? new Date(entry.modifiedAt).toLocaleString() : "—"}
      </span>
      <Hint content={`${share.toFixed(2)}% ${t("占当前目录")}`}><span className="w-14 shrink-0 text-right text-xs tabular text-text-muted">
        {share >= 0.1 ? `${share.toFixed(1)}%` : "<0.1%"}
      </span></Hint>
      <span className="flex w-20 shrink-0 items-center justify-end gap-0.5 opacity-0 transition group-hover:opacity-100">
        <Hint content={t("AI 解读")}><button type="button" className="focus-ring interactive rounded p-1 text-text-secondary hover:text-accent" onClick={onExplain}>
          <Sparkles size={14} />
        </button></Hint>
        <Hint content={t("在访达中显示")}><button type="button" className="focus-ring interactive rounded p-1 text-text-secondary hover:bg-surface-2 hover:text-text" onClick={onReveal}>
          <FolderOpen size={14} />
        </button></Hint>
        <Hint content={t("移到废纸篓")}><button type="button" className="focus-ring interactive rounded p-1 text-text-secondary hover:bg-surface-2 hover:text-text" onClick={onTrash}>
          <Trash2 size={14} />
        </button></Hint>
      </span>
    </div>
  );
}

function TreemapTileView({
  tile,
  viewport,
  onDrill,
  onRemainder,
}: {
  tile: HierarchicalTreemapTile;
  viewport: { width: number; height: number };
  onDrill: (path: string) => void;
  onRemainder: (sel: RemainderSelection) => void;
}) {
  const t = useT();
  const tint = TILE_TINTS[tile.colorIndex % TILE_TINTS.length];
  const isRemainder = tile.kind === "remainder";
  const clickable = isRemainder ? Boolean(tile.remainder) : Boolean(tile.entry?.path);
  const onClick = () => {
    if (isRemainder && tile.remainder) onRemainder(tile.remainder);
    else if (tile.entry?.path) onDrill(tile.entry.path);
  };

  // 像素边界夹取：相邻块共享边、最外块贴合画布，不会被 overflow 裁掉文字边缘。
  const left = pixelCoordinate((tile.left / 100) * viewport.width, viewport.width, 0);
  const right = pixelCoordinate(((tile.left + tile.width) / 100) * viewport.width, viewport.width, 0);
  const top = pixelCoordinate((tile.top / 100) * viewport.height, viewport.height, 0);
  const bottom = pixelCoordinate(((tile.top + tile.height) / 100) * viewport.height, viewport.height, 0);
  const boxWidth = Math.max(0, right - left);
  const boxHeight = Math.max(0, bottom - top);

  // 标签分级：小色块不堆文字，的信息交给 hover 提示（对齐 CachePal 的 compact/tiny/unlabeled）。
  const compact = boxWidth < 160 || boxHeight < 88;
  const tiny = boxWidth < 72 || boxHeight < 52;
  const unlabeled = boxWidth < 40 || boxHeight < 28;
  const hideMetrics = compact && (boxWidth < 48 || boxHeight < 56);

  return (
    <Hint content={`${tile.entry?.name ?? t("其他")} · ${formatBytes(tile.bytes)}${tile.entryCount != null ? ` · ${tile.entryCount}` : ""}`}><button
      type="button"
      onClick={onClick}
      disabled={!clickable}
      className={`focus-ring interactive treemap-tile absolute overflow-hidden border text-left ${compact ? "treemap-tile-compact" : ""} ${tiny ? "treemap-tile-tiny" : ""} ${unlabeled ? "treemap-tile-unlabeled" : ""}`}
      style={{
        left: `${left}px`,
        top: `${top}px`,
        width: `${boxWidth}px`,
        height: `${boxHeight}px`,
        background: `color-mix(in srgb, var(--accent) ${tint}, var(--surface))`,
        zIndex: tile.depth,
      }}
    >
      {tile.headerHeight > 0 && tile.entry && (
        <span className="flex items-center gap-1 truncate px-1.5 font-medium" style={{ height: tile.headerHeight }}>
          <Folder size={11} className="shrink-0" />
          <span className="truncate text-xs">{tile.entry.name}</span>
          <span className="ml-auto shrink-0 text-2xs tabular opacity-70">{formatBytes(tile.bytes)}</span>
        </span>
      )}
      {tile.headerHeight === 0 && !unlabeled && (
        <span className={`flex h-full flex-col justify-end ${tiny ? "p-1" : "p-1.5"}`}>
          <span className={`truncate font-medium ${tiny ? "text-2xs" : "text-xs"}`}>{isRemainder ? t("其他") : tile.entry?.name}</span>
          {!hideMetrics && <span className="truncate text-2xs tabular opacity-70">{formatBytes(tile.bytes)}</span>}
        </span>
      )}
    </button></Hint>
  );
}

function Badge({ children }: { children: React.ReactNode }) {
  return <span className="mr-1 inline-block rounded bg-surface-2 px-1.5 py-0.5 text-2xs text-text-secondary">{children}</span>;
}

function formatTime(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleString();
}
