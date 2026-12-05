import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { FileSearch, FolderOpen, RefreshCw, Search, Trash2, Undo2, X } from "lucide-react";
import { Events } from "@wailsio/runtime";
import { Button } from "@/components/Button";
import { EmptyState } from "@/components/EmptyState";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { FileScanIntro, ScanLocationPicker, type FileScanMode } from "@/components/FileScanIntro";
import { VolumeScanDialog } from "@/components/FileScanModeDialogs";
import { CustomScanDialog } from "@/components/CustomScanDialog";
import { Modal } from "@/components/Modal";
import { Select } from "@/components/controls";
import { OperationResultDetails, type OperationResultEntry } from "@/components/OperationResultDetails";
import { UnifiedScanProgress } from "@/components/UnifiedScanProgress";
import { ToolPageShell } from "@/components/ToolPageShell";
import { SizeText } from "@/components/SizeText";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import {
  cancelLargeFiles,
  deleteLargeFiles,
  filterLargeFiles,
  scanLargeFiles,
  scanCustomLargeFiles,
  selectScanFolder,
  undoLargeFiles,
  type FileCleanProgress,
  type FileCleanResult,
  type LargeFilesResult,
} from "@/services/api";
import { Hint } from "@/components/Hint";

// 结果分批渲染：先渲染前 N 条，「加载更多」追加（对齐 CachePal 的分批策略，
// 避免一次挂载数千行 DOM）。
const RENDER_BATCH = 200;

// 阈值预设（MB），对齐 CachePal 的 LARGE_FILE_MINIMUM_PRESETS。
const MIN_MB_PRESETS = [50, 100, 500, 1024, 5120];

/** 事件载荷按 Wails3 的多种包装形式解包（与 SlimView 同款防御写法）。 */
function unwrapEvent(e: unknown): any {
  const raw = (e as any)?.data ?? e;
  return Array.isArray(raw) ? raw[0] : raw;
}

/**
 * 大文件清理页（系统维护模块）。扫描只读；删除走回收站、可撤销。
 * 阈值变更调后端 Filter 内存重过滤（不重扫，CachePal 语义）；
 * 删除只接受当前扫描会话内的路径（服务端校验，双保险）。
 */
export function LargeFilesView() {
  const t = useT();
  const showToast = useToastStore((s) => s.show);
  const settings = useSettingsStore((s) => s.settings);
  const updateSetting = useSettingsStore((s) => s.update);

  const enabled = settings.largeFilesEnabled === true;
  const [roots, setRoots] = useState<string[]>(settings.largeFilesRoots ?? []);
  const [minMB, setMinMB] = useState<number>(settings.largeFileMinMB ?? 100);
  // 扫描模式：标准=主目录；选择磁盘=系统盘+所选卷；自定义=指定目录+阈值。
  const [scanMode, setScanMode] = useState<FileScanMode>("standard");
  const [volumeDialogOpen, setVolumeDialogOpen] = useState(false);
  const [customDialogOpen, setCustomDialogOpen] = useState(false);

  const [phase, setPhase] = useState<"idle" | "scanning" | "done">("idle");
  const [scanId, setScanId] = useState<string | null>(null);
  const [result, setResult] = useState<LargeFilesResult | null>(null);
  const [progress, setProgress] = useState<FileCleanProgress | null>(null);
  // 已耗时：扫描开始时间 + 500ms 心跳计时（事件间隔可能很长，本地计时保证连续走动）。
  const [scanStartedAt, setScanStartedAt] = useState<number | null>(null);
  const [renderCount, setRenderCount] = useState(RENDER_BATCH);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [quickScan, setQuickScan] = useState<boolean>(false);

  const [confirmOpen, setConfirmOpen] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [deleteResult, setDeleteResult] = useState<FileCleanResult | null>(null);
  // 是否已有可展示的结果（供一次性事件回调读取，避免闭包读到过期 state）。
  const hasResultRef = useRef(false);

  // 扫描事件：进度 / 完成 / 错误（与后端 sysmaint:largefiles:* 对应）。
  // 订阅一次；taskID 用 ref 比对，避免过期事件污染新扫描。
  const scanIdRef = useRef<string | null>(null);
  useEffect(() => {
    const offs = [
      Events.On("sysmaint:largefiles:progress", (e: unknown) => {
        const p = unwrapEvent(e) as FileCleanProgress;
        if (p?.taskId && p.taskId === scanIdRef.current) setProgress(p);
      }),
      Events.On("sysmaint:largefiles:done", (e: unknown) => {
        const dto = unwrapEvent(e) as LargeFilesResult;
        if (!dto || dto.taskId !== scanIdRef.current) return;
        setResult({ ...dto, roots: dto.roots ?? [], entries: dto.entries ?? [] });
        hasResultRef.current = true;
        setSelected(new Set());
        setRenderCount(RENDER_BATCH);
        setProgress(null);
        setPhase("done");
      }),
      Events.On("sysmaint:largefiles:error", (e: unknown) => {
        const p = unwrapEvent(e) as FileCleanProgress;
        if (!p || p.taskId !== scanIdRef.current) return;
        setProgress(null);
        setPhase(hasResultRef.current ? "done" : "idle");
        showToast(p.error || t("扫描失败"), "error");
      }),
    ];
    return () => {
      for (const off of offs) {
        try {
          off();
        } catch {
          /* ignore */
        }
      }
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const startScan = useCallback(
    (opts?: { roots?: string[]; minMB?: number; mode?: FileScanMode; taskPromise?: Promise<string>; quick?: boolean }) => {
      const scanRoots = opts?.roots ?? roots;
      const threshold = opts?.minMB ?? minMB;
      const nextMode = opts?.mode ?? scanMode;
      const useQuick = opts?.quick ?? false;
      // 未选择目录时默认扫描用户主目录（与界面文案一致）。
      const effectiveRoots = scanRoots.length > 0 ? scanRoots : ["~"];
      setScanMode(nextMode);
      setRoots(scanRoots);
      void (opts?.taskPromise ?? scanLargeFiles(effectiveRoots, threshold, useQuick ? "quick" : "full")).then((taskId) => {
        if (!taskId) {
          showToast(t("大文件清理未启用"), "error");
          return;
        }
        scanIdRef.current = taskId;
        setScanId(taskId);
        setResult(null);
        hasResultRef.current = false;
        setDeleteResult(null);
        setSelected(new Set());
        setProgress({ 
          taskId, 
          stage: useQuick ? "快速扫描中..." : "分析中...", 
          filesScanned: 0, 
          bytesScanned: 0, 
          elapsedMs: 0 
        });
        setScanStartedAt(Date.now());
        setPhase("scanning");
      });
    },
    [roots, minMB, scanMode, showToast, t],
  );


  /** 菜单选择即发起扫描：标准直接扫主目录；另两项先收集真实范围。 */
  const selectMode = (mode: FileScanMode) => {
    if (mode === "standard") {
      startScan({ roots: settings.largeFilesRoots?.length ? settings.largeFilesRoots : ["~"], mode });
    } else if (mode === "volumes") {
      setVolumeDialogOpen(true);
    } else {
      setCustomDialogOpen(true);
    }
  };

  /** 阈值变更：内存重过滤，不重扫；持久化到设置。 */
  const changeThreshold = (mb: number) => {
    setMinMB(mb);
    updateSetting("largeFileMinMB", mb);
    if (scanId) {
      void filterLargeFiles(scanId, mb).then((res) => {
        setResult((prev) => (prev ? { ...prev, ...res } : res));
        setSelected(new Set());
        setRenderCount(RENDER_BATCH);
      });
    }
  };

  const addFolder = async () => {
    const dir = await selectScanFolder("largefiles");
    if (!dir) return;
    setRoots((prev) => (prev.includes(dir) ? prev : [...prev, dir]));
  };

  const removeFolder = (dir: string) => setRoots((prev) => prev.filter((x) => x !== dir));

  const selectedBytes = useMemo(() => {
    if (!result) return 0;
    const byPath = new Map(result.entries.map((e) => [e.path, e.size]));
    let sum = 0;
    selected.forEach((p) => (sum += byPath.get(p) ?? 0));
    return sum;
  }, [result, selected]);

  const toggle = (path: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  const runDelete = async () => {
    if (!scanId || selected.size === 0) return;
    setDeleting(true);
    try {
      const out = await deleteLargeFiles(scanId, Array.from(selected));
      setDeleteResult(out);
      setConfirmOpen(false);
      setSelected(new Set());
      // 会话对账：从本地结果中移除已删除路径（CachePal removePaths 语义）。
      if (out.items?.length && result) {
        const removed = new Set(out.items.filter((i) => i.status === "deleted").map((i) => i.path));
        if (removed.size > 0) {
          const entries = result.entries.filter((e) => !removed.has(e.path));
          const totalBytes = entries.reduce((a, e) => a + e.size, 0);
          setResult({ ...result, entries, totalCount: entries.length, returnedCount: entries.length, totalBytes });
        }
      }
      if (out.failedCount > 0) showToast(t("部分项目未删除"), "info");
    } finally {
      setDeleting(false);
    }
  };

  const undoDelete = async () => {
    if (!deleteResult?.taskId) return;
    const ok = await undoLargeFiles(deleteResult.taskId);
    if (ok) {
      showToast(t("已恢复"), "success");
      setDeleteResult(null);
      startScan();
    } else {
      showToast(t("恢复失败"), "error");
    }
  };

  // 设置开关关闭时整页提示（侧栏入口本身已隐藏，这里是兜底）。
  if (!enabled) {
    return (
      <ToolPageShell title={t("大文件清理")}>
        <EmptyState
          title={t("大文件清理未启用")}
          description={t("在设置的「系统维护」分区开启后可用")}
          actionLabel={t("打开设置")}
          onAction={() => showToast(t("请先在设置中开启大文件清理"), "info")}
          icon={FileSearch}
        />
      </ToolPageShell>
    );
  }

  const entries = result?.entries ?? [];
  const idle = phase === "idle";
  const sizeLabel = (mb: number) => (mb >= 1024 ? `${(mb / 1024).toFixed(mb % 1024 === 0 ? 0 : 1)}GB` : `${mb}MB`);

  return (
    <ToolPageShell
      title={t("大文件清理")}
      subtitle={idle ? undefined : t("扫描所选位置中大于等于 {size} 的文件", { size: sizeLabel(minMB) })}
      actions={
        idle ? (
          <div className="flex items-center gap-2">
            <span className="text-xs text-text-secondary">{t("最小文件大小")}</span>
            <Select
              value={String(minMB)}
              onChange={(v) => changeThreshold(Number(v))}
              options={MIN_MB_PRESETS.map((mb) => ({ value: String(mb), label: `≥ ${sizeLabel(mb)}` }))}
              label={t("最小文件大小")}
            />
            <ScanLocationPicker
              roots={roots}
              onAdd={() => void addFolder()}
              onRemove={removeFolder}
              onClear={() => setRoots([])}
              t={t}
            />
          </div>
        ) : phase === "done" && entries.length > 0 ? (
          <Button variant="primary" icon={RefreshCw} onClick={() => startScan()}>
            {t("重新扫描")}
          </Button>
        ) : null
      }
      divided={false}
      bodyClassName={idle ? "flex flex-col" : "p-4 sm:p-5"}
      /* 底栏：唯一主操作。有勾选才激活（DESIGN §4：底栏是全局选择反馈）。 */
      footer={
        phase === "done" && (
          <div className="flex items-center justify-between gap-3">
            <div className="text-sm text-text-secondary">
              {selected.size > 0 ? (
                <>
                  {t("已选择")} <span className="tabular font-medium text-text">{selected.size}</span> {t("项")} ·{" "}
                  <span className="tabular font-medium text-text">{formatBytes(selectedBytes)}</span>
                </>
              ) : (
                <span className="text-text-muted">{t("未选择任何项")}</span>
              )}
            </div>
            <Button
              variant="primary"
              icon={Trash2}
              disabled={selected.size === 0}
              onClick={() => setConfirmOpen(true)}
            >
              {t("移入回收站")}
            </Button>
          </div>
        )
      }
    >
      {idle && (
        <FileScanIntro
          kind="large"
          title={t("查找大文件")}
          description={t("扫描所选位置中大小不低于 {size} 的文件", { size: sizeLabel(minMB) })}
          onScan={() => (scanMode === "custom" ? setCustomDialogOpen(true) : startScan())}
          scanMode={scanMode}
          onSelectMode={selectMode}
          t={t}
        />
      )}

      {!idle && (
        <>
      {/* 扫描范围卡片：根列表 + 目录选择 + 开始扫描。 */}
      <div className="card mb-4 p-4">
        <div className="mb-2 flex items-center justify-between gap-3">
          <div className="text-sm font-medium">{t("扫描范围")}</div>
          <Button variant="secondary" size="sm" icon={FolderOpen} onClick={() => void addFolder()}>
            {t("选择目录")}
          </Button>
        </div>
        {roots.length === 0 ? (
          <p className="text-xs text-text-muted">{t("添加要扫描的目录，缺省为用户主目录")}</p>
        ) : (
          <div className="flex flex-wrap gap-1.5">
            {roots.map((r) => (
              <span key={r} className="flex items-center gap-1 rounded-md bg-surface-2 px-2 py-1 text-xs">
                <span className="max-w-[280px] truncate font-mono">{r}</span>
                <button
                  type="button"
                  aria-label={t("移除")}
                  className="focus-ring interactive rounded-sm p-0.5 text-text-muted hover:text-text"
                  onClick={() => setRoots((prev) => prev.filter((x) => x !== r))}
                >
                  <X size={12} />
                </button>
              </span>
            ))}
          </div>
        )}
        <div className="mt-3 space-y-3">
          <div className="flex flex-wrap items-center gap-3">
            <div className="flex items-center gap-2 text-sm">
              <span className="text-text-secondary">{t("最小文件大小")}</span>
              <Select
                value={String(minMB)}
                onChange={(v) => changeThreshold(Number(v))}
                options={MIN_MB_PRESETS.map((mb) => ({ value: String(mb), label: sizeLabel(mb) }))}
                label={t("最小文件大小")}
              />
            </div>
            <label className="flex cursor-pointer items-center gap-1.5 text-xs text-text-secondary">
              <input
                type="checkbox"
                id="quick-scan"
                checked={quickScan}
                onChange={(e) => setQuickScan(e.target.checked)}
                disabled={phase === "scanning"}
              />
              {t("快速扫描（仅 macOS）")}
            </label>
          </div>
          <div className="flex justify-end">
            <Button variant="primary" icon={Search} onClick={() => startScan({ quick: quickScan })} disabled={phase === "scanning"}>
              {result ? t("重新扫描") : t("开始扫描")}
            </Button>
          </div>
        </div>
      </div>

      {phase === "scanning" && (
        <UnifiedScanProgress
          kind="largefile"
          progress={progress}
          startedAt={scanStartedAt}
          onCancel={() => void cancelLargeFiles()}
        />
      )}

      {phase === "done" && deleteResult && (
        <div className="card p-4">
          <div className="flex items-center justify-between gap-3">
            <div className="text-sm font-medium">
              {t("清理完成")} · {t("已释放")}{" "}
              <span className="tabular font-medium">{formatBytes(deleteResult.reclaimed)}</span> ·{" "}
              {t("文件已移到废纸篓")}
              {deleteResult.failedCount > 0 && (
                <span className="ml-1 text-2xs text-text-muted">
                  （{t("{count} 个失败", { count: deleteResult.failedCount })}）
                </span>
              )}
            </div>
            <Button variant="secondary" size="sm" icon={Undo2} onClick={() => void undoDelete()}>
              {t("撤销")}
            </Button>
          </div>
          <div className="mt-3">
            <OperationResultDetails
              entries={(deleteResult.items ?? []).map(
                (i): OperationResultEntry => ({ label: i.path, status: i.status, note: i.note }),
              )}
            />
          </div>
        </div>
      )}

      {phase === "done" && !deleteResult && entries.length === 0 && (
        <EmptyState
          title={t("当前范围没有符合条件的大文件")}
          description={t("可以降低大小条件或重新选择扫描范围")}
          actionLabel={t("重新扫描")}
          onAction={() => startScan()}
          icon={FileSearch}
        />
      )}

      {phase === "done" && !deleteResult && entries.length > 0 && (
        <>
          <AIAnalysisCard
            mode="result"
            domain="large-files"
            scanResult={result}
            compact
            onAdvice={(advice) => {
              if (advice.action === "show_details" || advice.action === "navigate_to") {
                // 展示/导航：定位到匹配的文件，滚动到列表中（通过选中高亮提示）。
                const path = entries.find((e) => e.name === advice.target)?.path;
                if (path) {
                  setSelected(new Set([path]));
                  showToast(t("已定位到「{name}」", { name: advice.target }), "info");
                }
              } else if (advice.action === "run_scan") {
                void startScan();
              }
            }}
          />
          <div className="card overflow-hidden">
          <div className="flex items-center justify-between gap-3 border-b border-border px-4 py-2.5 text-sm">
            <div>
              {t("发现 {count} 个大于等于 {size} 的文件", { count: result!.totalCount, size: sizeLabel(minMB) })}
              <span className="ml-2 text-text-muted">· {t("共占用")} {formatBytes(result!.totalBytes)}</span>
              {result!.truncated && <span className="ml-2 text-2xs text-text-muted">（{t("仅显示前 2000 项")}）</span>}
              {result!.scanTruncated && (
                <span className="ml-2 text-2xs text-accent">
                  （{t("扫描达到文件数上限，结果可能不完整")}）
                </span>
              )}
            </div>
            <label className="flex cursor-pointer items-center gap-1.5 text-xs text-text-secondary">
              <input
                type="checkbox"
                aria-label={t("全选当前结果")}
                checked={selected.size === entries.length && entries.length > 0}
                onChange={(e) => {
                  setSelected(e.target.checked ? new Set(entries.map((x) => x.path)) : new Set());
                }}
              />
              {t("全选当前结果")}
            </label>
          </div>
          <div className="max-h-[46vh] overflow-y-auto">
            <table className="w-full text-sm">
              <thead className="sticky top-0 bg-surface text-2xs text-text-muted">
                <tr>
                  <th className="w-8 px-2" />
                  <th className="px-2 py-1.5 text-left font-normal">{t("文件名")}</th>
                  <th className="px-2 py-1.5 text-left font-normal">{t("路径")}</th>
                  <th className="px-2 py-1.5 text-right font-normal">{t("大小")}</th>
                  <th className="px-2 py-1.5 text-right font-normal">{t("修改时间")}</th>
                </tr>
              </thead>
              <tbody>
                {entries.slice(0, renderCount).map((e) => (
                  <tr key={e.path} className="border-t border-border hover:bg-surface-2">
                    <td className="px-2">
                      <input
                        type="checkbox"
                        aria-label={e.name}
                        checked={selected.has(e.path)}
                        onChange={() => toggle(e.path)}
                      />
                    </td>
                    <td className="max-w-[220px] truncate px-2 py-1.5">{e.name}</td>
                    <Hint content={e.path}><td className="max-w-[320px] truncate px-2 py-1.5 font-mono text-2xs text-text-muted">
                      {e.parentPath}
                    </td></Hint>
                    <td className="px-2 py-1.5 text-right tabular-nums">
                      <SizeText bytes={e.size} />
                    </td>
                    <td className="px-2 py-1.5 text-right text-2xs text-text-muted tabular-nums">{e.modified.slice(0, 10)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {renderCount < entries.length && (
            <div className="border-t border-border px-4 py-2 text-center">
              <Button variant="secondary" size="sm" onClick={() => setRenderCount((c) => c + RENDER_BATCH)}>
                {t("加载更多")}（{entries.length - renderCount}）
              </Button>
            </div>
          )}
          </div>
        </>
      )}

      {/* 确认清单：分组清单 + 后果提示（DESIGN §3：删除前必有清单）。 */}
      <Modal open={confirmOpen} onClose={() => !deleting && setConfirmOpen(false)} label={t("确认移入回收站")} width={520}>
        <h2 className="text-lg font-semibold">{t("确认移入回收站")}</h2>
        <p className="mt-2 text-sm text-text-secondary">
          {t("所选 {count} 个文件（共 {size}）将移入系统回收站，可随时撤销。", {
            count: selected.size,
            size: formatBytes(selectedBytes),
          })}
        </p>
        <div className="mt-3 max-h-48 space-y-1 overflow-y-auto rounded-lg bg-surface-2 px-3 py-2 text-xs text-text-secondary">
          {entries
            .filter((e) => selected.has(e.path))
            .slice(0, 100)
            .map((e) => (
              <div key={e.path} className="flex items-center justify-between gap-2">
                <Hint content={e.path}><span className="truncate">{e.name}</span></Hint>
                <span className="tabular-nums text-text-muted">{formatBytes(e.size)}</span>
              </div>
            ))}
          {selected.size > 100 && <div className="text-text-muted">…{t("已选择")} {selected.size}</div>}
        </div>
        <p className="mt-2 text-xs text-text-muted">{t("受保护或无法访问的文件会自动跳过。")}</p>
        <div className="mt-5 flex justify-end gap-2">
          <Button data-safe-cancel variant="secondary" disabled={deleting} onClick={() => setConfirmOpen(false)}>
            {t("取消")}
          </Button>
          <Button variant="danger" spinning={deleting} onClick={() => void runDelete()}>
            {t("移入回收站")}
          </Button>
        </div>
      </Modal>
        </>
      )}

      <VolumeScanDialog
        open={volumeDialogOpen}
        onClose={() => setVolumeDialogOpen(false)}
        onConfirm={(scanRoots) => {
          setVolumeDialogOpen(false);
          startScan({ roots: scanRoots, mode: "volumes" });
        }}
        t={t}
      />
      <CustomScanDialog
        open={customDialogOpen}
        onClose={() => setCustomDialogOpen(false)}
        onScan={({ prefs, prepare }) => {
          const scanRoots = prepare.roots ?? [];
          startScan({
            mode: "custom",
            roots: scanRoots,
            minMB,
            taskPromise: scanCustomLargeFiles(prepare.scanId, prefs, minMB),
          });
        }}
        t={t}
      />
    </ToolPageShell>
  );
}
