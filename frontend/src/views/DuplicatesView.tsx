import { VirtualList } from "@/components/VirtualList";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Copy, FolderOpen, RefreshCw, Search, Trash2, Undo2, X } from "lucide-react";
import { Events } from "@wailsio/runtime";
import { Button } from "@/components/Button";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { EmptyState } from "@/components/EmptyState";
import { FileScanIntro, ScanLocationPicker, type FileScanMode } from "@/components/FileScanIntro";
import { VolumeScanDialog } from "@/components/FileScanModeDialogs";
import { CustomScanDialog } from "@/components/CustomScanDialog";
import { Modal } from "@/components/Modal";
import { Select } from "@/components/controls";
import { OperationResultDetails, type OperationResultEntry } from "@/components/OperationResultDetails";
import { UnifiedScanProgress } from "@/components/UnifiedScanProgress";
import { ToolPageShell } from "@/components/ToolPageShell";
import { useT } from "@/lib/i18n";
import { formatBytes } from "@/lib/format";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import {
  cancelDuplicates,
  deleteDuplicates,
  getDuplicateGroups,
  scanDuplicates,
  scanCustomDuplicates,
  selectScanFolder,
  undoDuplicates,
  type DupEntry,
  type DupGroup,
  type DuplicatesResult,
  type FileCleanProgress,
  type FileCleanResult,
} from "@/services/api";
import { Hint } from "@/components/Hint";

// 阈值预设（KB），对齐 CachePal 的 DUPLICATE_FILE_MINIMUM_PRESETS。
const MIN_KB_PRESETS = [200, 1024, 10240, 102400, 512000];
// 智能选择保留规则（与设置 duplicateKeeperRule 的取值一致）。
type KeeperRule = "shortestPath" | "shortestName" | "oldestModified" | "newestModified";
const KEEPER_RULES: KeeperRule[] = ["shortestPath", "shortestName", "oldestModified", "newestModified"];

/** 事件载荷按 Wails3 的多种包装形式解包（与 SlimView 同款防御写法）。 */
function unwrapEvent(e: unknown): any {
  const raw = (e as any)?.data ?? e;
  return Array.isArray(raw) ? raw[0] : raw;
}

/** keeper 规则：在组内选出要保留的那一份（CachePal suggestedGroupPaths 语义）。 */
function keeperOf(group: DupGroup, rule: KeeperRule): DupEntry | undefined {
  const list = [...group.members];
  const byPathLen = (a: DupEntry, b: DupEntry) => a.path.length - b.path.length;
  const byNameLen = (a: DupEntry, b: DupEntry) => a.name.length - b.name.length;
  const byMod = (a: DupEntry, b: DupEntry) => a.modified.localeCompare(b.modified);
  switch (rule) {
    case "shortestPath":
      list.sort(byPathLen);
      break;
    case "shortestName":
      list.sort(byNameLen);
      break;
    case "oldestModified":
      list.sort(byMod);
      break;
    case "newestModified":
      list.sort((a, b) => byMod(b, a));
      break;
  }
  return list[0];
}

/**
 * 重复文件清理页（系统维护模块）。两段哈希管线由后端执行（analyzing →
 * validating → hashing）；前端只做选择辅助：智能选择按 keeper 规则选副本、
 * 每组至少保留一份（最后一份不可勾选）——服务端 ValidateDeletion 仍强制校验。
 */
export function DuplicatesView() {
  const t = useT();
  const showToast = useToastStore((s) => s.show);
  const settings = useSettingsStore((s) => s.settings);
  const updateSetting = useSettingsStore((s) => s.update);

  const enabled = settings.duplicateFilesEnabled === true;
  const [roots, setRoots] = useState<string[]>(settings.duplicateFilesRoots ?? []);
  const [minKB, setMinKB] = useState<number>(settings.duplicateFileMinKB ?? 200);
  const [keeperRule, setKeeperRule] = useState<KeeperRule>(settings.duplicateKeeperRule ?? "shortestPath");
  // 扫描模式：标准=主目录；选择磁盘=系统盘+所选卷；自定义=指定目录+阈值。
  const [scanMode, setScanMode] = useState<FileScanMode>("standard");
  const [volumeDialogOpen, setVolumeDialogOpen] = useState(false);
  const [customDialogOpen, setCustomDialogOpen] = useState(false);

  const [phase, setPhase] = useState<"idle" | "scanning" | "done">("idle");
  const [scanId, setScanId] = useState<string | null>(null);
  const [result, setResult] = useState<DuplicatesResult | null>(null);
  const [progress, setProgress] = useState<FileCleanProgress | null>(null);
  // 已耗时：扫描开始时间 + 500ms 心跳计时（与大文件清理页同款）。
  const [scanStartedAt, setScanStartedAt] = useState<number | null>(null);
  // selected: path -> 所属组 ID（勾选联动按组校验「至少保留一份」）。
  const [selected, setSelected] = useState<Map<string, string>>(new Map());
  const [loadingMore, setLoadingMore] = useState(false);

  const [confirmOpen, setConfirmOpen] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [deleteResult, setDeleteResult] = useState<FileCleanResult | null>(null);

  const scanIdRef = useRef<string | null>(null);
  const hasResultRef = useRef(false);

  useEffect(() => {
    const offs = [
      Events.On("sysmaint:duplicates:progress", (e: unknown) => {
        const p = unwrapEvent(e) as FileCleanProgress;
        if (p?.taskId && p.taskId === scanIdRef.current) setProgress(p);
      }),
      Events.On("sysmaint:duplicates:done", (e: unknown) => {
        const dto = unwrapEvent(e) as DuplicatesResult;
        if (!dto || dto.taskId !== scanIdRef.current) return;
        setResult({ ...dto, locations: dto.locations ?? [], groups: dto.groups ?? [] });
        hasResultRef.current = true;
        setSelected(new Map());
        setProgress(null);
        setPhase("done");
      }),
      Events.On("sysmaint:duplicates:error", (e: unknown) => {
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
    (opts?: { roots?: string[]; minKB?: number; mode?: FileScanMode; taskPromise?: Promise<string> }) => {
      const scanRoots = opts?.roots ?? roots;
      const threshold = opts?.minKB ?? minKB;
      const nextMode = opts?.mode ?? scanMode;
      // 未选择目录时默认扫描用户的磁盘（系统盘；后端遍历期自动跳过受保护路径）。
      const effectiveRoots = scanRoots.length > 0 ? scanRoots : ["/"];
      setScanMode(nextMode);
      setRoots(scanRoots);
      void (opts?.taskPromise ?? scanDuplicates(effectiveRoots, threshold)).then((taskId) => {
        if (!taskId) {
          showToast(t("重复文件清理未启用"), "error");
          return;
        }
        scanIdRef.current = taskId;
        setScanId(taskId);
        setResult(null);
        hasResultRef.current = false;
        setDeleteResult(null);
        setSelected(new Map());
        setProgress({ taskId, stage: "analyzing", filesScanned: 0, bytesScanned: 0, elapsedMs: 0 });
        setScanStartedAt(Date.now());
        setPhase("scanning");
      });
    },
    [roots, minKB, scanMode, showToast, t],
  );

  /** 菜单选择即发起扫描：标准直接扫主目录；另两项先收集真实范围。 */
  const selectMode = (mode: FileScanMode) => {
    if (mode === "standard") {
      startScan({ roots: settings.duplicateFilesRoots?.length ? settings.duplicateFilesRoots : ["~"], mode });
    } else if (mode === "volumes") {
      setVolumeDialogOpen(true);
    } else {
      setCustomDialogOpen(true);
    }
  };

  /** 组内勾选：拒绝移除每组的最后一份保留（前端拦截；后端仍强制校验）。 */
  const toggle = (group: DupGroup, entry: DupEntry) => {
    if (entry.policy === "protected") return;
    setSelected((prev) => {
      const next = new Map(prev);
      if (next.has(entry.path)) {
        next.delete(entry.path);
        return next;
      }
      // 该组其余未被勾选的 cleanable 成员数 == 0 时，这份就是最后的保留，禁止勾选。
      const others = group.members.filter(
        (m) => m.path !== entry.path && m.policy === "cleanable" && !next.has(m.path),
      );
      if (others.length === 0) {
        showToast(t("每组至少保留一个副本，最后一份不可移入回收站"), "info");
        return prev;
      }
      next.set(entry.path, group.id);
      return next;
    });
  };

  /** 组级快捷：按 keeper 规则勾选除保留者外的全部 cleanable 副本。 */
  const selectGroup = (group: DupGroup) => {
    setSelected((prev) => {
      const next = new Map(prev);
      const keeper = keeperOf(group, keeperRule);
      let added = 0;
      for (const m of group.members) {
        if (m.policy !== "cleanable") continue;
        if (keeper && m.path === keeper.path) {
          next.delete(m.path);
          continue;
        }
        if (!next.has(m.path)) added++;
        next.set(m.path, group.id);
      }
      if (added > 0) showToast(t("选择 {count} 个副本", { count: added }), "info");
      return next;
    });
  };

  /** 智能选择：对所有组应用 keeper 规则；受保护组全保。 */
  const smartSelect = () => {
    if (!result) return;
    const next = new Map<string, string>();
    let count = 0;
    for (const g of result.groups) {
      const cleanable = g.members.filter((m) => m.policy === "cleanable");
      if (cleanable.length === 0) continue; // 全受保护组：不可删，跳过
      const keeper = keeperOf(g, keeperRule);
      for (const m of cleanable) {
        if (keeper && m.path === keeper.path) continue;
        next.set(m.path, g.id);
        count++;
      }
    }
    setSelected(next);
    if (count > 0) showToast(t("已选择 {count} 个副本", { count }), "info");
  };

  const loadMore = async () => {
    if (!scanId || !result || loadingMore) return;
    setLoadingMore(true);
    try {
      const page = await getDuplicateGroups(scanId, result.groups.length, 200);
      if (page.groups.length > 0) {
        setResult({ ...result, groups: [...result.groups, ...page.groups] });
      }
    } finally {
      setLoadingMore(false);
    }
  };

  const addFolder = async () => {
    const dir = await selectScanFolder("dupes");
    if (!dir) return;
    setRoots((prev) => (prev.includes(dir) ? prev : [...prev, dir]));
  };

  const removeFolder = (dir: string) => setRoots((prev) => prev.filter((x) => x !== dir));

  const selectedPaths = useMemo(() => Array.from(selected.keys()), [selected]);
  const selectedReclaim = useMemo(() => {
    if (!result) return 0;
    const byPath = new Map<string, DupGroup>();
    result.groups.forEach((g) => g.members.forEach((m) => byPath.set(m.path, g)));
    let sum = 0;
    selectedPaths.forEach((p) => (sum += byPath.get(p)?.bytesPerFile ?? 0));
    return sum;
  }, [result, selectedPaths]);

  const runDelete = async () => {
    if (!scanId || selectedPaths.length === 0) return;
    setDeleting(true);
    try {
      const out = await deleteDuplicates(scanId, selectedPaths);
      setDeleteResult(out);
      setConfirmOpen(false);
      setSelected(new Map());
      // 会话对账：从本地分组中移除已删除副本；成员 <2 的组丢弃（后端同步做）。
      if (result) {
        const removed = new Set((out.items ?? []).filter((i) => i.status === "deleted").map((i) => i.path));
        if (removed.size > 0) {
          const groups = result.groups
            .map((g) => ({ ...g, members: g.members.filter((m) => !removed.has(m.path)) }))
            .filter((g) => g.members.length > 1);
          const totalReclaim = groups.reduce((a, g) => a + g.reclaimBytes, 0);
          setResult({ ...result, groups, groupCount: groups.length, totalReclaim });
        }
      }
      if (out.failedCount > 0) showToast(t("部分项目未删除"), "info");
    } finally {
      setDeleting(false);
    }
  };

  const undoDelete = async () => {
    if (!deleteResult?.taskId) return;
    const ok = await undoDuplicates(deleteResult.taskId);
    if (ok) {
      showToast(t("已恢复"), "success");
      setDeleteResult(null);
      startScan();
    } else {
      showToast(t("恢复失败"), "error");
    }
  };

  if (!enabled) {
    return (
      <ToolPageShell title={t("重复文件清理")}>
        <EmptyState
          title={t("重复文件清理未启用")}
          description={t("在设置的「系统维护」分区开启后可用")}
          actionLabel={t("打开设置")}
          onAction={() => showToast(t("请先在设置中开启重复文件清理"), "info")}
          icon={Copy}
        />
      </ToolPageShell>
    );
  }

  const groups = result?.groups ?? [];
  const idle = phase === "idle";
  const sizeLabel = (kb: number) =>
    kb >= 1024 * 1024 ? `${(kb / 1024 / 1024).toFixed(kb % (1024 * 1024) === 0 ? 0 : 1)}GB`
      : kb >= 1024 ? `${(kb / 1024).toFixed(kb % 1024 === 0 ? 0 : 1)}MB`
        : `${kb}KB`;

  return (
    <ToolPageShell
      title={t("重复文件清理")}
      subtitle={idle ? undefined : t("扫描所选位置中大于等于 {size} 的文件，查找内容完全相同的副本", { size: sizeLabel(minKB) })}
      actions={
        idle ? (
          <div className="flex items-center gap-2">
            <span className="text-xs text-text-secondary">{t("最小文件大小")}</span>
            <Select
              value={String(minKB)}
              onChange={(v) => {
                const kb = Number(v);
                setMinKB(kb);
                updateSetting("duplicateFileMinKB", kb);
              }}
              options={MIN_KB_PRESETS.map((kb) => ({ value: String(kb), label: `≥ ${sizeLabel(kb)}` }))}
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
        ) : phase === "done" && groups.length > 0 ? (
          <Button variant="primary" icon={RefreshCw} onClick={() => startScan()}>
            {t("重新扫描")}
          </Button>
        ) : null
      }
      divided={false}
      bodyClassName={idle ? "flex flex-col" : "p-4 sm:p-5"}
      footer={
        phase === "done" && (
          <div className="flex items-center justify-between gap-3">
            <div className="text-sm text-text-secondary">
              {selectedPaths.length > 0 ? (
                <>
                  {t("已选择")} <span className="tabular font-medium text-text">{selectedPaths.length}</span> {t("项")} ·{" "}
                  <span className="tabular font-medium text-text">{formatBytes(selectedReclaim)}</span>
                </>
              ) : (
                <span className="text-text-muted">{t("未选择任何项")}</span>
              )}
            </div>
            <Button variant="primary" icon={Trash2} disabled={selectedPaths.length === 0} onClick={() => setConfirmOpen(true)}>
              {t("移入回收站")}
            </Button>
          </div>
        )
      }
    >
      {idle && (
        <FileScanIntro
          kind="duplicates"
          title={t("查找重复文件")}
          description={t("扫描所选位置中大小不低于 {size} 的文件，查找内容完全相同的副本", { size: sizeLabel(minKB) })}
          onScan={() => (scanMode === "custom" ? setCustomDialogOpen(true) : startScan())}
          scanMode={scanMode}
          onSelectMode={selectMode}
          t={t}
        />
      )}

      {!idle && (
        <>
      {/* 扫描范围卡片。 */}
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
        <div className="mt-3 flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2 text-sm">
            <span className="text-text-secondary">{t("最小文件")}</span>
            <Select
              value={String(minKB)}
              onChange={(v) => {
                const kb = Number(v);
                setMinKB(kb);
                updateSetting("duplicateFileMinKB", kb);
              }}
              options={MIN_KB_PRESETS.map((kb) => ({ value: String(kb), label: sizeLabel(kb) }))}
              label={t("最小文件")}
            />
          </div>
          <div className="flex items-center gap-2">
            <div className="flex items-center gap-2 text-sm">
              <span className="text-text-secondary">{t("智能选择方式")}</span>
              <Select
                value={keeperRule}
                onChange={(rule) => {
                  setKeeperRule(rule);
                  updateSetting("duplicateKeeperRule", rule);
                }}
                options={KEEPER_RULES.map((rule) => ({
                  value: rule,
                  label: t(
                    rule === "shortestPath"
                      ? "保留路径最短的文件"
                      : rule === "shortestName"
                        ? "保留文件名最短的文件"
                        : rule === "oldestModified"
                          ? "保留最早修改的文件"
                          : "保留最近修改的文件",
                  ),
                }))}
                label={t("智能选择方式")}
              />
            </div>
            {phase === "done" && (
              <Button variant="secondary" size="sm" onClick={smartSelect}>
                {t("智能选择")}
              </Button>
            )}
            <Button variant="primary" icon={Search} onClick={() => startScan()} disabled={phase === "scanning"}>
              {result ? t("重新扫描") : t("开始扫描")}
            </Button>
          </div>
        </div>
      </div>

      {phase === "scanning" && (
        <UnifiedScanProgress
          kind="duplicate"
          progress={progress}
          startedAt={scanStartedAt}
          onCancel={() => void cancelDuplicates()}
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

      {phase === "done" && !deleteResult && groups.length === 0 && (
        <EmptyState
          title={t("没有发现符合条件的重复文件")}
          description={t("可以降低最小文件大小或选择其他位置后重新扫描")}
          actionLabel={t("重新扫描")}
          onAction={startScan}
          icon={Copy}
        />
      )}

      {phase === "done" && !deleteResult && groups.length > 0 && (
        <>
          <AIAnalysisCard
            mode="items"
            domain="duplicates"
            items={groups.map((g) => ({
              id: g.id,
              name: t("{count} 个副本", { count: g.members.length }),
              category: "duplicates",
              sizeBytes: g.reclaimBytes,
              itemCount: g.members.length,
              risk: "confirm",
              selectable: g.members.some((m) => m.policy === "cleanable"),
              note: g.sharedHint || undefined,
            }))}
            compact
            onAdvice={(advice) => {
              if (advice.action === "show_details" || advice.action === "navigate_to") {
                // 定位建议的重复组：选中该组全部可清理成员，让它高亮可见。
                const group = groups.find((g) => g.id === advice.target);
                if (group) selectGroup(group);
              } else if (advice.action === "run_scan") {
                startScan();
              }
            }}
          />
          <div className="mb-3 flex items-center justify-between gap-3 text-sm">
            <div>
              {t("发现 {count} 组重复文件", { count: result!.groupCount })}
              <span className="ml-2 text-text-muted">
                · {t("最多可释放")} <span className="tabular font-medium text-text">{formatBytes(result!.totalReclaim)}</span>
              </span>
            </div>
            <span className="text-2xs text-text-muted">{t("受保护位置中的文件始终保留；每组至少保留 1 个副本")}</span>
          </div>
          <div className="space-y-3">
            <VirtualList items={groups} itemKey={(g) => g.id} label={t("重复文件组")} estimateSize={200} maxHeight={600} gap={12} renderItem={(g) => {
              const protectedCount = g.members.filter((m) => m.policy === "protected").length;
              const allProtected = protectedCount === g.members.length;
              const selectableCount = g.members.length - protectedCount;
              const selectedInGroup = g.members.filter((m) => selected.has(m.path)).length;
              return (
                <div key={g.id} className="card p-4">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="text-sm font-medium">
                      {t("{count} 个副本 · 每个 {size}", { count: g.members.length, size: formatBytes(g.bytesPerFile) })}
                      <span className="ml-2 text-text-muted">
                        · {t("最多可释放")} <span className="tabular">{formatBytes(g.reclaimBytes)}</span>
                      </span>
                    </div>
                    <Button
                      variant="secondary"
                      size="sm"
                      disabled={allProtected || selectableCount < 2}
                      onClick={() => selectGroup(g)}
                    >
                      {t("选择 {count} 个副本", { count: Math.max(selectableCount - 1, 0) })}
                    </Button>
                  </div>
                  {g.note && <div className="mt-1 text-2xs text-text-muted">{t(g.note)}</div>}
                  <div className="mt-2 space-y-1">
                    <VirtualList items={g.members} itemKey={(m) => m.path} label={t("重复文件副本")} maxHeight={360} renderItem={(m) => {
                      const isProtected = m.policy === "protected";
                      const checked = selected.has(m.path);
                      return (
                        <label
                          key={m.path}
                          className={`flex items-center gap-2 rounded-md px-2 py-1.5 text-sm ${
                            isProtected ? "opacity-60" : "hover:bg-surface-2"
                          }`}
                        >
                          <input
                            type="checkbox"
                            disabled={isProtected}
                            checked={checked}
                            onChange={() => toggle(g, m)}
                            aria-label={m.path}
                          />
                          <Hint content={m.path}><span className="min-w-0 flex-1 truncate font-mono text-xs">
                            {m.path}
                          </span></Hint>
                          {isProtected && (
                            <span className="shrink-0 rounded-full border border-border px-1.5 py-0.5 text-2xs text-text-muted">
                              {t("受保护")}
                            </span>
                          )}
                        </label>
                      );
                    }} />
                  </div>
                  {selectedInGroup > 0 && (
                    <div className="mt-1 text-2xs text-text-muted">
                      {t("已选择")} {selectedInGroup} / {selectableCount}
                    </div>
                  )}
                </div>
              );
            }} />
          </div>
          {groups.length < result!.groupCount && (
            <div className="mt-3 text-center">
              <Button variant="secondary" size="sm" spinning={loadingMore} onClick={() => void loadMore()}>
                {t("加载更多")}（{result!.groupCount - groups.length}）
              </Button>
            </div>
          )}
        </>
      )}

      {/* 确认清单（DESIGN §3：删除前必有清单）。 */}
      <Modal open={confirmOpen} onClose={() => !deleting && setConfirmOpen(false)} label={t("确认移入回收站")} width={520}>
        <h2 className="text-lg font-semibold">{t("确认移入回收站")}</h2>
        <p className="mt-2 text-sm text-text-secondary">
          {t("所选 {count} 个副本（最多释放 {size}）将移入系统回收站，可随时撤销。", {
            count: selectedPaths.length,
            size: formatBytes(selectedReclaim),
          })}
        </p>
        <div className="mt-3 max-h-48 space-y-1 overflow-y-auto rounded-lg bg-surface-2 px-3 py-2 text-xs text-text-secondary">
          {selectedPaths.slice(0, 100).map((p) => (
            <Hint content={p}><div key={p} className="truncate font-mono">
              {p}
            </div></Hint>
          ))}
          {selectedPaths.length > 100 && <div className="text-text-muted">…{t("已选择")} {selectedPaths.length}</div>}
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
            minKB,
            taskPromise: scanCustomDuplicates(prepare.scanId, prefs, minKB),
          });
        }}
        t={t}
      />
    </ToolPageShell>
  );
}
