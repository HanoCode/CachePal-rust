import { t } from "@/lib/i18n";
import { create } from "zustand";
import { Events } from "@wailsio/runtime";
import type { AgentStats, DiskInfo, ScanState, ScanSummary } from "@/services/types";
import { cancelScanSummary, fetchAgents, fetchDisk, fetchLastScan, fetchScanSummary } from "@/services/api";
import { openPrivacySettings } from "@/services/api";
import { showToast } from "@/stores/toastStore";
import { perfMonitor } from "@/utils/perfMonitor";

/**
 * Mirrors the backend task state machine (§6). The backend TaskService is the
 * single source of truth; this store only reflects it. Scan progress comes from
 * REAL per-rule events (task:scan:progress) emitted as each measurement
 * finishes — not a fake timer.
 */

export interface ScanProgress {
  current: string;
  done: number;
  total: number;
  filesChecked: number;
  bytesScanned: number;
}

interface ScanStore {
  state: ScanState;
  summary: ScanSummary | null;
  /** 启动时独立拉取的磁盘容量，不依赖全量扫描。 */
  headerDisk: DiskInfo | null;
  agents: AgentStats[] | null;
  progress: ScanProgress | null;
  /** 本次扫描开始的时间戳（毫秒），用于计算已用时间与剩余时间。 */
  startedAt: number | null;
  /** True while the initial scan promise is in flight. */
  error: string | null;
  /** 用户收起进度面板后为 true：扫描继续，但结果页面保持可见。 */
  background: boolean;
  /** 用户已点取消、等待后端停止并返回期间为 true：按钮禁用防止重复点击。 */
  cancelling: boolean;
  permissionPrompt: boolean;
  permissionPaths: number;
  dismissPermissionPrompt: () => void;
  openPermissionSettings: () => Promise<void>;

  startScan: () => Promise<void>;
  /** 中断进行中的扫描；结果丢弃，保留上一次扫描快照。 */
  cancelScan: () => Promise<void>;
  /** 自定义规则扫描完成后直接应用后端返回的摘要（扫描已在后端完成）。 */
  setSummary: (summary: ScanSummary) => void;
  /** 启动时读取持久化结果并回填；扫描中/已有结果时不覆盖。 */
  loadLastScan: () => Promise<void>;
  /** 强制从持久化快照恢复上次扫描结果（深度清理页「上次扫描」历史入口）。 */
  restoreLastScan: () => Promise<boolean>;
  loadDisk: () => Promise<void>;
  loadAgents: () => Promise<void>;
  setBackground: (v: boolean) => void;
  clearError: () => void;
}

let subscribed = false;
/** 进度事件节流：后端每完成一条规则就发一次事件，全量 set 会让订阅大列表的
 *  组件高频重渲染，扫描期间页面卡死。这里合并到约 10fps，末帧不丢。 */
let progressTimer: ReturnType<typeof setTimeout> | null = null;
let pendingProgress: ProgressPayload | null = null;

type ProgressPayload = { current: string; done: number; total: number; filesChecked: number; bytesScanned: number };

function flushProgress() {
  progressTimer = null;
  const next = pendingProgress;
  pendingProgress = null;
  if (!next) return;
  // 逐字段比较：内容没变就不触发订阅者重渲染。
  const prev = useScanStore.getState().progress;
  if (
    prev &&
    prev.current === next.current &&
    prev.done === next.done &&
    prev.total === next.total &&
    prev.filesChecked === next.filesChecked &&
    prev.bytesScanned === next.bytesScanned
  ) {
    return;
  }
  useScanStore.setState({ progress: next });
}

function scheduleProgress(next: ProgressPayload) {
  pendingProgress = next;
  if (progressTimer !== null) return;
  progressTimer = setTimeout(flushProgress, 100);
}

/** 扫描结束时丢弃尚未下发的进度帧，避免结束之后又飘一帧旧进度。 */
function dropPendingProgress() {
  if (progressTimer !== null) clearTimeout(progressTimer);
  progressTimer = null;
  pendingProgress = null;
}

export const useScanStore = create<ScanStore>((set, get) => ({
  state: "idle",
  summary: null,
  headerDisk: null,
  agents: null,
  progress: null,
  startedAt: null,
  error: null,
  background: false,
  cancelling: false,
  permissionPrompt: false,
  permissionPaths: 0,

  /** 启动恢复上次结果；若扫描已开始或已有结果则跳过，避免覆盖新数据。 */
  loadLastScan: async () => {
    if (get().state !== "idle" || get().summary) return;
    try {
      const saved = await fetchLastScan();
      if (saved && get().state === "idle" && !get().summary) {
        set({ summary: saved, state: "done", progress: null });
      }
    } catch {
      // 文件缺失/损坏时保持空态，不影响本次启动。
    }
  },

  setSummary: (summary) => set({
    summary, state: "done", progress: null, error: null, background: false, startedAt: Date.now(),
  }),

  /** 深度清理页历史入口：从持久化快照恢复上次扫描结果，强制覆盖当前状态。 */
  restoreLastScan: async () => {
    try {
      const saved = await fetchLastScan();
      if (!saved) return false;
      set({ summary: saved, state: "done", progress: null, error: null, background: false });
      return true;
    } catch {
      return false;
    }
  },

  /** 启动即取系统卷容量；失败时保留 null，顶栏卡片显示占位。 */
  loadDisk: async () => {
    try {
      set({ headerDisk: await fetchDisk() });
    } catch {
      // leave null; the chip shows the placeholder state
    }
  },

  startScan: async () => {
    // In-flight guard: a second scan while one is running would race the
    // backend's TryLock (which rejects with a cancelled summary) and could
    // overwrite a fresh summary with an older one. Ignore re-entries.
    if (get().state === "scanning") return;

    // Subscribe once to the backend's real streaming events.
    if (!subscribed) {
      subscribed = true;
      Events.On("task:scan:progress", (e: any) => {
        // Wails3 may deliver the payload as e.data, or wrapped in a 1-element
        // array depending on the channel; unwrap defensively.
        const raw = e?.data ?? e;
        const d = Array.isArray(raw) ? raw[0] : raw;
        if (!d || typeof d.current !== "string") return;
        scheduleProgress({ current: d.current, done: d.done ?? 0, total: d.total ?? 0, filesChecked: d.filesChecked ?? 0, bytesScanned: d.bytesScanned ?? 0 });
      });
      // Backend emits task:error on failed scans (including background/protocol
      // scans with no awaiting promise). Surface the message instead of swallowing it.
      Events.On("task:error", (e: any) => {
        const raw = e?.data ?? e;
        const d = Array.isArray(raw) ? raw[0] : raw;
        const msg = typeof d === "string" ? d : d?.message;
        if (msg) set({ error: msg });
      });
    }

    dropPendingProgress();
    const scanStartedAt = performance.now();
    set({ state: "scanning", error: null, background: false, cancelling: false, startedAt: Date.now(), progress: { current: t("准备中…"), done: 0, total: 0, filesChecked: 0, bytesScanned: 0 } });
    try {
      // The summary and the agents breakdown come from the SAME scan; fetch
      // them in parallel so a slow/failing agents call can't leave the UI
      // stuck at "100% scanned" with no data (the reported bug).
      const [summary, agents] = await Promise.all([
        fetchScanSummary(),
        fetchAgents().catch(() => null),
      ]);
      // 用户中断：后端未落盘/未写历史，这里保留上次 summary 并回到空闲态。
      if (summary?.cancelled) {
        perfMonitor.record("scan.cancelled", performance.now() - scanStartedAt);
        dropPendingProgress();
        set({ state: "idle", progress: null, background: false, cancelling: false, startedAt: null, error: null });
        showToast(t("扫描已取消"), "info");
        return;
      }
      if (!summary || summary.sources.length === 0) {
        // A failed scan now rejects above, so reaching here means a real,
        // successful scan that simply found no cache — show the honest empty state.
        const denied = summary?.coverage?.permissionDenied ?? 0;
        perfMonitor.record("scan.empty", performance.now() - scanStartedAt);
        dropPendingProgress();
        set({ summary, agents, error: null, background: false, state: "done", progress: null, cancelling: false, permissionPrompt: denied > 0, permissionPaths: denied });
        return;
      }
      const denied = summary?.coverage?.permissionDenied ?? 0;
      perfMonitor.record("scan.completed", performance.now() - scanStartedAt);
      dropPendingProgress();
      set({ summary, agents, error: null, background: false, state: "done", progress: null, cancelling: false, permissionPrompt: denied > 0, permissionPaths: denied });
    } catch (e) {
      // Go Scan now returns an error on failure, so a rejected promise means the
      // scan did not complete. Clear summary so Dashboard renders the error state
      // (its error box lives in the `!summary` branch) instead of stale/empty results.
      perfMonitor.record("scan.failed", performance.now() - scanStartedAt);
      dropPendingProgress();
      set({
        error: e instanceof Error ? e.message : t("扫描失败"),
        state: "idle",
        summary: null,
        progress: null,
        background: false,
        cancelling: false,
        permissionPrompt: false,
        permissionPaths: 0,
      });
    }
  },

  cancelScan: async () => {
    // 防重复点击：取消请求发出后等待 Scan 返回，由 startScan 的出口重置。
    if (get().state !== "scanning" || get().cancelling) return;
    set({ cancelling: true });
    await cancelScanSummary();
    // race 兜底：扫描恰已结束时无人再清标志，这里直接复位。
    if (get().state !== "scanning") set({ cancelling: false });
  },

  loadAgents: async () => {
    if (useScanStore.getState().agents) return;
    try {
      set({ agents: await fetchAgents() });
    } catch {
      // leave agents null; the view shows an empty state
    }
  },

  setBackground: (v) => set({ background: v }),
  dismissPermissionPrompt: () => set({ permissionPrompt: false }),
  openPermissionSettings: async () => {
    await openPrivacySettings();
    // macOS applies TCC changes asynchronously; a later scan re-probes it.
    set({ permissionPrompt: false });
  },
  clearError: () => set({ error: null }),
}));
