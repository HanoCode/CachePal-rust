import { create } from "zustand";
import type { SkillsList } from "@/services/types";
import { fetchSkills } from "@/services/api";

/**
 * 技能清单 store：持有最近一次扫描结果与加载状态。
 * 后端 SkillsService 是唯一真相源；本 store 只镜像清单数据，
 * 不在本地重新扫描文件系统（§1：前端不 stat）。
 */
interface SkillsStore {
  list: SkillsList | null;
  loading: boolean;
  error: string | null;
  load: () => Promise<void>;
}

export const useSkillsStore = create<SkillsStore>((set) => ({
  list: null,
  loading: false,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const list = await fetchSkills();
      set({ list, loading: false });
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e), loading: false });
    }
  },
}));
