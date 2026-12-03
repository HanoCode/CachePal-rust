import { create } from "zustand";
import type { AiAgentsList } from "@/services/types";
import { fetchAiAgents } from "@/services/api";

/**
 * AI 工具清单 store：持有最近一次扫描结果与加载状态。
 * 后端 AIAgentsService 是唯一真相源；本 store 只镜像清单数据，
 * 不在本地重新扫描文件系统（§1：前端不 stat）。
 */
interface AiAgentsStore {
  list: AiAgentsList | null;
  loading: boolean;
  error: string | null;
  load: () => Promise<void>;
}

export const useAiAgentsStore = create<AiAgentsStore>((set) => ({
  list: null,
  loading: false,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const list = await fetchAiAgents();
      set({ list, loading: false });
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e), loading: false });
    }
  },
}));
