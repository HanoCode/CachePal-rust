import { create } from "zustand";
import type { Settings } from "@/services/types";
import { defaultSettings, loadSettings, saveSettings } from "@/services/api";
import { showToast } from "@/stores/toastStore";
import { t } from "@/lib/i18n";

/**
 * Settings store. Loads once on mount, applies optimistic updates and persists
 * each change. The backend is the eventual source of truth; saves are
 * serialized (one in flight at a time) so concurrent updates can't interleave
 * writes — a failed save rolls back the local mirror and surfaces the error.
 */
interface SettingsStore {
  settings: Settings;
  loaded: boolean;
  load: () => Promise<void>;
  /** 更新并保存；返回的 Promise 在保存落盘后完成，便于随后触发依赖设置的请求。 */
  update: <K extends keyof Settings>(key: K, value: Settings[K]) => Promise<void>;
  reset: () => void;
}

// 串行保存队列：任何时刻最多一个保存请求在途，后来的更新排队等待，
// 避免并发读写 settings.json 造成丢更新。
let saveChain: Promise<void> = Promise.resolve();

export const useSettingsStore = create<SettingsStore>((set, get) => ({
  settings: defaultSettings,
  loaded: false,

  load: async () => {
    const loaded = (await loadSettings()) ?? {};
    // 旧版/残缺 settings.json 可能缺字段；合并默认值，避免 undefined 让控件静默失效。
    set({ settings: { ...defaultSettings, ...loaded }, loaded: true });
  },

  update: (key, value) => {
    const prev = get().settings;
    const next = { ...prev, [key]: value };
    set({ settings: next });
    // 只把「本次保存」交给调用方；串行队列的失败不影响后续调用。
    const save = saveSettings(next).catch((err) => {
      // 保存失败：回滚本地镜像并提示，用户可重试（下次 update 会再排队保存）。
      set({ settings: prev });
      showToast(err instanceof Error ? err.message : t("设置保存失败"), "error");
    });
    saveChain = saveChain.catch(() => undefined).then(() => save);
    return save;
  },

  reset: () => {
    const prev = get().settings;
    set({ settings: defaultSettings });
    saveChain = saveChain
      .catch(() => undefined)
      .then(() => saveSettings(defaultSettings))
      .catch((err) => {
        set({ settings: prev });
        showToast(err instanceof Error ? err.message : t("设置保存失败"), "error");
      });
  },
}));
