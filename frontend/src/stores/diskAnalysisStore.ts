import { create } from "zustand";
import { Events } from "@wailsio/runtime";
import {
  cancelDiskScan,
  deleteDiskEntries,
  fetchDiskDiff,
  fetchDiskResult,
  fetchDiskSnapshots,
  scanDiskShallow,
  startDiskScan,
  undoDiskDelete,
  type DiskAnalysisResult,
  type DiskDiff,
  type DiskSnapshotMeta,
} from "@/services/api";

/**
 * 磁盘空间分析状态（系统维护模块）。进度来自真实后端事件
 * sysmaint:diskanalysis:progress（100ms 节流）/ done；下钻、后退/前进都是
 * 对新路径重新 StartScan（dirindex 缓存加速），前端永不自行 stat 文件系统。
 */

export type DiskTab = "distribution" | "changes";
export type DiskPhase = "idle" | "scanning" | "done" | "error";

interface DiskProgress {
  currentPath: string;
  filesScanned: number;
  bytesScanned: number;
  elapsedMs: number;
}

interface DiskAnalysisStore {
  tab: DiskTab;
  /** 当前选中的分析根路径（范围选择）。 */
  scope: string;
  /** 本次分析起点（后退/前进的 home）。 */
  root: string;
  phase: DiskPhase;
  progress: DiskProgress | null;
  result: DiskAnalysisResult | null;
  error: string | null;
  /** 路径导航历史（下钻入栈，后退/前进移动游标）。 */
  navHistory: string[];
  navIndex: number;
  /** 空间变化页。 */
  snapshots: DiskSnapshotMeta[];
  snapshotsRoot: string;
  diff: DiskDiff | null;
  diffLoading: boolean;
  /** 最近一次移入回收站的撤销令牌。 */
  lastDeleteTaskId: string | null;

  setTab: (tab: DiskTab) => void;
  setScope: (scope: string) => void;
  /** 扫描 root；historyIndex 之后的「前进」分支被截断。 */
  startScan: (root: string, opts?: { silent?: boolean; taskId?: string }) => Promise<void>;
  cancelScan: () => Promise<void>;
  /** 在当前结果内下钻（等价于对子路径重新分析，通常命中缓存很快）。 */
  drillDown: (path: string) => Promise<void>;
  /**
   * 逐层下钻：只展开 path 的直接子项（不走后台完整扫描）。
   *
   * preferQuick 默认 false。实机对比表明系统索引路径并不稳定更快
   * （单进程串行输出 vs 并发遍历），且只覆盖已索引文件、口径也不同；
   * 因此它只作为显式选项保留，不作为默认。
   * 返回 true 表示本次确实使用了索引结果（界面应据此提示不完整）。
   */
  drillDownQuick: (path: string, preferQuick?: boolean) => Promise<boolean>;
  goBack: () => Promise<void>;
  goForward: () => Promise<void>;
  goHome: () => Promise<void>;
  canGoBack: () => boolean;
  canGoForward: () => boolean;
  /** 把当前视图定位到路径栈中的任意一项。 */
  navigate: (path: string) => Promise<void>;
  loadSnapshots: (root: string) => Promise<void>;
  compareSnapshots: (root: string, idA: string, idB: string) => Promise<void>;
  clearDiff: () => void;
  /** 把选中条目移入回收站；返回撤销任务 ID（失败为 null）。 */
  deleteEntries: (paths: string[]) => Promise<string | null>;
  undoDelete: () => Promise<boolean>;
  reset: () => void;
}

let subscribed = false;
/** 当前扫描任务 ID：过滤旧任务迟到的事件。 */
let activeTaskId = "";

export const useDiskAnalysisStore = create<DiskAnalysisStore>((set, get) => ({
  tab: "distribution",
  scope: "",
  root: "",
  phase: "idle",
  progress: null,
  result: null,
  error: null,
  navHistory: [],
  navIndex: -1,
  snapshots: [],
  snapshotsRoot: "",
  diff: null,
  diffLoading: false,
  lastDeleteTaskId: null,

  setTab: (tab) => set({ tab }),
  setScope: (scope) => set({ scope }),

  startScan: async (root, opts) => {
    if (!root) return;
    // 自定义规则扫描由调用方先启动并传入 taskId，避免重复发起标准扫描。
    const taskId = opts?.taskId || await startDiskScan(root);
    if (!taskId) {
      // 未启用：后端返回空任务 ID；提示走视图层的设置引导。
      set({ phase: "error", error: "磁盘空间分析未启用" });
      return;
    }
    activeTaskId = taskId;
    if (!opts?.silent) {
      set((st) => {
        // 截断「前进」分支后入栈。
        const history = [...st.navHistory.slice(0, st.navIndex + 1), root];
        return {
          phase: "scanning",
          progress: { currentPath: root, filesScanned: 0, bytesScanned: 0, elapsedMs: 0 },
          error: null,
          scope: root,
          navHistory: history,
          navIndex: history.length - 1,
        };
      });
    } else {
      set({ phase: "scanning", progress: { currentPath: root, filesScanned: 0, bytesScanned: 0, elapsedMs: 0 }, error: null });
    }
  },

  cancelScan: async () => {
    await cancelDiskScan();
  },

  drillDown: async (path) => {
    await get().startScan(path, { silent: true });
    set((st) => {
      const history = [...st.navHistory.slice(0, st.navIndex + 1), path];
      return { navHistory: history, navIndex: history.length - 1 };
    });
  },

  drillDownQuick: async (path, preferQuick = false) => {
    if (!path) return false;
    // 进入「扫描中」占位：逐层展开同样可能耗时（完整逐层模式要测量每个子目录）。
    set({ phase: "scanning", progress: { currentPath: path, filesScanned: 0, bytesScanned: 0, elapsedMs: 0 }, error: null });
    let quick = false;
    let res;
    try {
      res = await scanDiskShallow(path, preferQuick ? "quick" : "shallow");
      quick = res.quickPath;
    } catch {
      // 索引不可用：回退完整逐层测量，绝不让界面停在错误态。
      try {
        res = await scanDiskShallow(path, "shallow");
      } catch (err) {
        set({ phase: "error", error: String(err), progress: null });
        return false;
      }
    }
    if (res.denied) {
      set({ phase: "error", error: "磁盘空间分析未启用", progress: null });
      return false;
    }
    // 逐层结果没有下钻历史内的余量分页与层级树；scanId 沿用当前会话，
    // 删除校验仍然只认后台完整扫描建立的会话（后端会拒绝会话外路径）。
    const st = get();
    const result: DiskAnalysisResult = {
      denied: false,
      scanId: st.result?.scanId ?? "",
      root: res.root,
      scannedAt: res.scannedAt,
      totalBytes: res.totalBytes,
      totalEntryCount: res.entries.reduce((n, e) => n + e.fileCount, 0),
      skippedCount: (res.coverage?.readErrors ?? 0) + (res.coverage?.permissionDenied ?? 0) + (res.coverage?.linkOrMount ?? 0),
      coverage: {
        permissionDenied: res.coverage?.permissionDenied ?? 0,
        readErrors: res.coverage?.readErrors ?? 0,
        linkOrMount: res.coverage?.linkOrMount ?? 0,
      },
      entries: res.entries,
      remainderCount: 0,
      directoryHierarchy: null,
    };
    const history = [...st.navHistory.slice(0, st.navIndex + 1), path];
    set({
      phase: "done",
      progress: null,
      error: null,
      result,
      root: path,
      scope: path,
      navHistory: history,
      navIndex: history.length - 1,
    });
    return quick;
  },

  goBack: async () => {
    const st = get();
    if (st.navIndex <= 0) return;
    set({ navIndex: st.navIndex - 1 });
    await get().startScan(st.navHistory[st.navIndex - 1], { silent: true });
  },

  goForward: async () => {
    const st = get();
    if (st.navIndex >= st.navHistory.length - 1) return;
    set({ navIndex: st.navIndex + 1 });
    await get().startScan(st.navHistory[st.navIndex + 1], { silent: true });
  },

  goHome: async () => {
    const st = get();
    if (!st.root) return;
    await get().navigate(st.root);
  },

  canGoBack: () => get().navIndex > 0,
  canGoForward: () => get().navIndex < get().navHistory.length - 1,

  navigate: async (path) => {
    const st = get();
    const idx = st.navHistory.indexOf(path);
    if (idx >= 0) {
      set({ navIndex: idx });
      await get().startScan(path, { silent: true });
      return;
    }
    await get().drillDown(path);
  },

  loadSnapshots: async (root) => {
    const list = await fetchDiskSnapshots(root);
    set({ snapshots: list.snapshots, snapshotsRoot: list.root ?? root, diff: null });
  },

  compareSnapshots: async (root, idA, idB) => {
    set({ diffLoading: true, diff: null });
    const diff = await fetchDiskDiff(root, idA, idB);
    set({ diff, diffLoading: false, error: diff.error ?? null });
  },

  clearDiff: () => set({ diff: null }),

  deleteEntries: async (paths) => {
    const st = get();
    if (!st.result || paths.length === 0) return null;
    const out = await deleteDiskEntries(st.result.scanId, paths);
    if (out.undoable && out.deletedCount > 0) {
      set({ lastDeleteTaskId: out.taskId });
      // 本地对账：从结果中移除已删除条目，并同步扣减 totals——
      // treemap/列表头部显示的是清理前口径，不扣减会高估剩余空间。
      const removed = new Set(out.items.filter((i) => i.status === "deleted").map((i) => i.path));
      if (removed.size > 0 && st.result) {
        const entries = st.result.entries.filter((e) => !removed.has(e.path));
        const removedBytes = st.result.entries
          .filter((e) => removed.has(e.path))
          .reduce((sum, e) => sum + e.bytes, 0);
        set({
          result: {
            ...st.result,
            entries,
            totalBytes: Math.max(0, st.result.totalBytes - removedBytes),
            totalEntryCount: Math.max(0, st.result.totalEntryCount - removed.size),
          },
        });
      }
      return out.taskId;
    }
    if (out.failedCount > 0) {
      const first = out.items.find((i) => i.status === "failed");
      set({ error: first?.note ?? "删除失败" });
    }
    return null;
  },

  undoDelete: async () => {
    const st = get();
    if (!st.lastDeleteTaskId) return false;
    const ok = await undoDiskDelete(st.lastDeleteTaskId);
    if (ok) set({ lastDeleteTaskId: null });
    return ok;
  },

  reset: () => {
    set({
      phase: "idle",
      progress: null,
      result: null,
      error: null,
      navHistory: [],
      navIndex: -1,
      diff: null,
      snapshots: [],
      lastDeleteTaskId: null,
    });
    activeTaskId = "";
  },
}));

/** 订阅后端事件（视图挂载时调用一次；返回退订函数）。 */
export function subscribeDiskEvents(): () => void {
  if (subscribed) return () => undefined;
  subscribed = true;
  // Wails3 可能以 e.data 或单元素数组包裹载荷；防御性解包。
  const unwrap = (e: unknown) => {
    const raw = (e as { data?: unknown })?.data ?? e;
    return Array.isArray(raw) ? raw[0] : raw;
  };
  const offProgress = Events.On("sysmaint:diskanalysis:progress", (e: unknown) => {
    const d = unwrap(e) as { taskId?: string; currentPath?: string; filesScanned?: number; bytesScanned?: number; elapsedMs?: number };
    if (!d || d.taskId !== activeTaskId) return;
    useDiskAnalysisStore.setState({
      progress: {
        currentPath: d.currentPath ?? "",
        filesScanned: d.filesScanned ?? 0,
        bytesScanned: d.bytesScanned ?? 0,
        elapsedMs: d.elapsedMs ?? 0,
      },
    });
  });
  const offDone = Events.On("sysmaint:diskanalysis:done", (e: unknown) => {
    const d = unwrap(e) as {
      taskId?: string;
      scanId?: string;
      root?: string;
      cancelled?: boolean;
      error?: string;
    };
    if (!d || d.taskId !== activeTaskId) return;
    if (d.cancelled) {
      const st = useDiskAnalysisStore.getState();
      // 取消回到上一个位置的结果（若有），否则回到空态。
      useDiskAnalysisStore.setState({ phase: st.result ? "done" : "idle", progress: null });
      return;
    }
    if (d.error) {
      useDiskAnalysisStore.setState({ phase: "error", error: d.error, progress: null });
      return;
    }
    // 结果本体经 Result(scanID) 拉取（事件只带小载荷）。
    void (async () => {
      const res = await fetchDiskResult(d.scanId ?? "");
      // 异步拉取期间用户可能又发起新分析：以当前代次为准，旧代次的结果
      // 不得覆盖新状态（否则旧结果会顶掉新一轮的进度/结果）。
      const st = useDiskAnalysisStore.getState();
      if (st.phase === "idle" && !activeTaskId) return;
      if (activeTaskId && d.taskId !== activeTaskId) return;
      if (res.error || res.denied) {
        useDiskAnalysisStore.setState({ phase: "error", error: res.error ?? "无法获取扫描结果", progress: null });
        return;
      }
      useDiskAnalysisStore.setState({ phase: "done", result: res, progress: null, scope: res.root });
    })();
  });
  return () => {
    offProgress();
    offDone();
    subscribed = false;
  };
}
