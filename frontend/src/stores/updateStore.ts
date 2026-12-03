import { create } from "zustand";
import {
  applyUpdate,
  checkForUpdate,
  downloadUpdate,
  getUpdateStatus,
  type UpdateStatus,
} from "@/services/update";

interface UpdateStore {
  status: UpdateStatus | null;
  dialogOpen: boolean;
  applyError: string;
  inited: boolean;
  /** 首次挂载时调用：开始轮询后端的更新状态。 */
  init: () => Promise<void>;
  openDialog: () => void;
  closeDialog: () => void;
  check: () => Promise<void>;
  download: () => Promise<void>;
  apply: () => Promise<void>;
}

/** 检查或下载进行中时每 0.5 秒取一次状态，否则每分钟取一次。 */
const BUSY_MS = 500;
const IDLE_MS = 60_000;
const FIRST_MS = 6_000; // 启动后等后端的自动检查（5 秒后开始）跑完再取

export const useUpdateStore = create<UpdateStore>((set, get) => {
  let timer: ReturnType<typeof setTimeout> | undefined;

  const schedule = (ms?: number) => {
    if (timer) clearTimeout(timer);
    const st = get().status?.state;
    const busy = st === "checking" || st === "downloading";
    timer = setTimeout(() => void refresh(), ms ?? (busy ? BUSY_MS : IDLE_MS));
  };

  const refresh = async () => {
    try {
      set({ status: await getUpdateStatus() });
    } catch {
      // 取状态失败时忽略，下一轮再取
    }
    schedule();
  };

  return {
    status: null,
    dialogOpen: false,
    applyError: "",
    inited: false,
    init: async () => {
      if (get().inited) return;
      set({ inited: true });
      // 先取一次状态，让设置页能立即显示当前版本号。
      try {
        set({ status: await getUpdateStatus() });
      } catch {
        // 取失败时忽略，由后续轮询重试
      }
      schedule(FIRST_MS);
    },
    openDialog: () => {
      set({ dialogOpen: true, applyError: "" });
      void get().check();
    },
    closeDialog: () => set({ dialogOpen: false }),
    check: async () => {
      try {
        set({ status: await checkForUpdate() });
      } catch (e) {
        set({ status: { ...(get().status as UpdateStatus), state: "error", error: String(e) } });
      }
      schedule();
    },
    download: async () => {
      set({ status: await downloadUpdate() });
      schedule();
    },
    apply: async () => {
      const err = await applyUpdate();
      if (err) set({ applyError: err });
    },
  };
});
