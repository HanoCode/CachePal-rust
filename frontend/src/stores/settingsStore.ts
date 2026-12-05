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
  /** 显式保存当前快照；与自动保存共用同一串行队列。 */
  save: () => Promise<void>;
  reset: () => void;
}

// 串行保存队列：任何时刻最多一个保存请求在途，后来的更新排队等待，
// 避免并发读写 settings.json 造成丢更新。
let saveChain: Promise<void> = Promise.resolve();

export const useSettingsStore = create<SettingsStore>((set, get) => {
  const reportSaveError = (err: unknown) => {
    showToast(err instanceof Error ? err.message : t("设置保存失败"), "error");
  };
  // 真正串行：写盘放进队列，避免连续输入时早到快照覆盖完整密钥。
  const enqueueSave = (snapshot: Settings, onFailure: (err: unknown) => void) => {
    const task = saveChain.catch(() => undefined).then(async () => {
      try {
        await saveSettings(snapshot);
      } catch (err) {
        onFailure(err);
        throw err;
      }
    });
    saveChain = task.catch(() => undefined);
    return task;
  };

  // 等待 load 完成的 Promise。load 未完成时内存里是 defaultSettings，
  // 此时任何写盘都会把用户已保存的配置清成默认值。
  let loadPromise: Promise<void> | null = null;
  const whenLoaded = () => {
    if (get().loaded) return Promise.resolve();
    if (!loadPromise) void get().load();
    return loadPromise ?? Promise.resolve();
  };

  return {
    settings: defaultSettings,
    loaded: false,

    load: () => {
      if (loadPromise) return loadPromise;
      loadPromise = (async () => {
        let loaded: Partial<Settings> = {};
        try {
          // 后端重启或 IPC 异常时 loadSettings 可能 reject/挂起；超时后回退默认值，
          // 否则 loaded 永远为 false，启动页不会退出。
          loaded = (await Promise.race([
            loadSettings(),
            new Promise<null>((resolve) => window.setTimeout(() => resolve(null), 3000)),
          ])) ?? {};
        } catch (err) {
          console.warn("[settings] load failed, using defaults", err);
        }
        // 旧版/残缺 settings.json 可能缺字段；合并默认值，避免 undefined 让控件静默失效。
        set({ settings: { ...defaultSettings, ...loaded }, loaded: true });
      })().finally(() => { loadPromise = null; });
      return loadPromise;
    },

    update: (key, value) => {
      const prev = get().settings;
      const next = { ...prev, [key]: value };
      set({ settings: next });
      // 未加载完成：只更新内存镜像，不写盘；等 load 完成后用最终快照落盘。
      if (!get().loaded) {
        void whenLoaded().then(() => {
          if (get().settings !== next) return; // 已被后续 update 覆盖
          void enqueueSave(next, (err) => {
            set((state) => (state.settings === next ? { settings: prev } : {}));
            reportSaveError(err);
          }).catch(() => undefined);
        });
        return Promise.resolve();
      }
      return enqueueSave(next, (err) => {
        // 仅当本地镜像仍是本次快照时回滚，避免覆盖后续更新。
        set((state) => (state.settings === next ? { settings: prev } : {}));
        reportSaveError(err);
      });
    },

    save: () => whenLoaded().then(() => enqueueSave(get().settings, reportSaveError)),

    reset: () => {
      const prev = get().settings;
      set({ settings: defaultSettings });
      void whenLoaded().then(() => enqueueSave(defaultSettings, (err) => {
        set((state) => (state.settings === defaultSettings ? { settings: prev } : {}));
        reportSaveError(err);
      }).catch(() => undefined));
    },
  };
});
