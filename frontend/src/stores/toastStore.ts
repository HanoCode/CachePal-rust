import { create } from "zustand";

export type ToastType = "success" | "error" | "info";

interface ToastState {
  message: string | null;
  type: ToastType;
  /** 显示一条轻提示；同一文案自动重置计时，避免连续点击时提前消失。 */
  show: (message: string, type?: ToastType) => void;
  clear: () => void;
}

const DURATION = 2000;

export const useToastStore = create<ToastState>((set, get) => {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return {
    message: null,
    type: "success",
    show: (message, type = "success") => {
      if (timer) clearTimeout(timer);
      set({ message, type });
      timer = setTimeout(() => get().clear(), DURATION);
    },
    clear: () => set({ message: null }),
  };
});

/** 供非组件代码调用（组件内也可直接用 store hook）。 */
export const showToast = (message: string, type: ToastType = "success") =>
  useToastStore.getState().show(message, type);
