import { create } from "zustand";
import { projectsReportCustom } from "@/services/api";
import { WorkbenchService } from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import type { Report } from "../../bindings/github.com/HanoCode/CachePal/internal/core/projects/models.js";

/**
 * 项目缓存扫描状态提升到全局：切菜单后视图卸载但扫描继续，
 * 侧栏进度指示与返回页面后的结果都依赖这份状态。
 *
 * 后端 ProjectsReport 是同步 binding 调用，没有逐项进度事件；
 * 因此这里只记录真实开始时间与阶段，不伪造已扫描数量。
 */

export type ProjectsScanPhase = "idle" | "scanning" | "done" | "error";

interface ProjectsScanStore {
  phase: ProjectsScanPhase;
  report: Report | null;
  error: string | null;
  /** 本次扫描开始时间（毫秒），用于真实计时。 */
  startedAt: number | null;
  /** 最近一次扫描的输入范围，供「重新扫描」复用。 */
  roots: string;
  minMB: number;
  scan: (roots: string, minMB: number) => Promise<void>;
  scanCustom: (
    scanId: string,
    prefs: Parameters<typeof projectsReportCustom>[1],
    minMB: number,
    roots: string,
  ) => Promise<void>;
  clearError: () => void;
}

function parseRoots(s: string): string[] {
  return s.split(/[,，\n]/).map((x) => x.trim()).filter(Boolean);
}

export const useProjectsScanStore = create<ProjectsScanStore>((set) => ({
  phase: "idle",
  report: null,
  error: null,
  startedAt: null,
  roots: "",
  minMB: 50,

  scan: async (roots, minMB) => {
    // 并发重入直接丢弃：后端同步扫描会互斥，重复发起只会让旧结果覆盖新状态。
    if (getPhase() === "scanning") return;
    set({ phase: "scanning", error: null, startedAt: Date.now(), roots, minMB });
    try {
      const next = await WorkbenchService.ProjectsReport(parseRoots(roots), Number(minMB) || 50);
      set({ phase: "done", report: next, startedAt: null });
    } catch (e) {
      set({ phase: "error", error: String(e), startedAt: null });
    }
  },

  scanCustom: async (scanId, prefs, minMB, roots) => {
    if (getPhase() === "scanning") return;
    set({ phase: "scanning", error: null, startedAt: Date.now(), roots, minMB });
    try {
      const next = await projectsReportCustom(scanId, prefs, Number(minMB) || 50);
      set({ phase: "done", report: next as Report, startedAt: null });
    } catch (e) {
      set({ phase: "error", error: String(e), startedAt: null });
    }
  },

  clearError: () => set({ error: null, phase: "idle" }),
}));

function getPhase(): ProjectsScanPhase {
  return useProjectsScanStore.getState().phase;
}

/** 侧栏圆环：只在真正有扫描在跑时为 true。 */
export function isProjectsScanning(): boolean {
  return getPhase() === "scanning";
}
