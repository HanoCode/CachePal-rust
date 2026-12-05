import { create } from "zustand";
import type { AiAgentsList } from "@/services/types";
import { fetchAiAgents } from "@/services/api";

/**
 * AI 工具清单 store：两阶段镜像后端结果。
 * 先取安装状态让卡片可用，再异步取缓存/会话明细；前端不自己 stat 文件。
 */
interface AiAgentsStore {
  list: AiAgentsList | null;
  /** 第一阶段：正在检测 agent。 */
  loading: boolean;
  /** 第二阶段：已显示 agent，正在异步测量缓存/会话明细。 */
  detailsLoading: boolean;
  error: string | null;
  /** 第二阶段失败：保留已显示的 agent，单独提示。 */
  detailError: string | null;
  load: () => Promise<void>;
}

/** 防止过期的异步明细覆盖新一轮扫描结果。 */
let scanSeq = 0;

export const useAiAgentsStore = create<AiAgentsStore>((set) => ({
  list: null,
  loading: false,
  detailsLoading: false,
  error: null,
  detailError: null,

  load: async () => {
    const seq = ++scanSeq;
    set({ loading: true, detailsLoading: true, error: null, detailError: null });
    try {
      // 先返回安装状态，卡片立即可用；明细不阻塞这一步。
      const quick = await fetchAiAgents("agents");
      if (seq !== scanSeq) return;
      set({ list: quick, loading: false });

      void fetchAiAgents("details")
        .then((list) => {
          if (seq === scanSeq) set({ list, detailsLoading: false });
        })
        .catch((e) => {
          if (seq === scanSeq) {
            set({
              detailsLoading: false,
              detailError: e instanceof Error ? e.message : String(e),
            });
          }
        });
    } catch (e) {
      if (seq === scanSeq) {
        set({
          error: e instanceof Error ? e.message : String(e),
          loading: false,
          detailsLoading: false,
          detailError: null,
        });
      }
    }
  },
}));
