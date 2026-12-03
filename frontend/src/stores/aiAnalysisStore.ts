import { create } from "zustand";
import { devtools } from "zustand/middleware";
import { analyzeSystem } from "@/services/api";
import type { SystemAnalysisRequest, SystemAnalysisResult } from "@/services/types";

interface AIAnalysisState {
  // 状态
  analyzing: boolean;
  lastResult: SystemAnalysisResult | null;
  error: string | null;
  
  // 请求历史
  requestHistory: Array<{
    id: string;
    request: SystemAnalysisRequest;
    result: SystemAnalysisResult | null;
    timestamp: Date;
  }>;
  
  // Actions
  analyze: (request: SystemAnalysisRequest) => Promise<SystemAnalysisResult | null>;
  cancel: () => void;
  clearResult: () => void;
  clearError: () => void;
}

export const useAIAnalysisStore = create<AIAnalysisState>()(
  devtools(
    (set, get) => ({
      analyzing: false,
      lastResult: null,
      error: null,
      requestHistory: [],
      
      analyze: async (request: SystemAnalysisRequest) => {
        // 取消之前的分析
        get().cancel();
        
        set({ analyzing: true, error: null });
        
        try {
          const result = await analyzeSystem(request);
          
          // 添加到历史记录
          set((state) => ({
            lastResult: result,
            analyzing: false,
            requestHistory: [
              {
                id: result.requestId,
                request,
                result,
                timestamp: new Date(),
              },
              ...state.requestHistory.slice(0, 49), // 保留最近50条
            ],
          }));
          
          return result;
        } catch (err) {
          const error = err instanceof Error ? err.message : String(err);
          set({ error, analyzing: false, lastResult: null });
          return null;
        }
      },
      
      cancel: () => {
        // 目前API不支持取消，但可以重置状态
        set({ analyzing: false });
      },
      
      clearResult: () => {
        set({ lastResult: null });
      },
      
      clearError: () => {
        set({ error: null });
      },
    }),
    { name: "AIAnalysisStore" }
  )
);