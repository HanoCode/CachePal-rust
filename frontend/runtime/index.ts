/**
 * @wailsio/runtime 兼容层。
 *
 * 原 CachePal 前端直接使用 Wails3 生成的绑定。这里保留同一套调用签名，
 * 把底层传输换成 Tauri：数字调用号 → service_call → Rust；Rust 未实现的
 * 方法回退到只读 fixture，保证基础框架阶段所有页面可交互。
 */

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { CALL_MAP } from "./callMap";
import { fixtureFor } from "./fixtures";

export interface CancellablePromise<T> extends Promise<T> {
  cancel: () => void;
}

const isTauri =
  typeof window !== "undefined" &&
  ("__TAURI_INTERNALS__" in window || "__TAURI__" in window);

const listeners = new Map<string, Set<(event: { data: unknown }) => void>>();

function emitLocal(name: string, payload: unknown): void {
  const set = listeners.get(name);
  if (!set) return;
  const event = { data: payload };
  for (const cb of [...set]) cb(event);
}

function cancellable<T>(run: () => Promise<T>): CancellablePromise<T> {
  let cancelled = false;
  const promise = new Promise<T>((resolve, reject) => {
    void run().then(
      (value) => (cancelled ? resolve(undefined as T) : resolve(value)),
      reject,
    );
  }) as CancellablePromise<T>;
  promise.cancel = () => { cancelled = true; };
  return promise;
}

interface ServiceEnvelope {
  kind: "value" | "notImplemented";
  value?: unknown;
}

async function callService(name: string, args: unknown[]): Promise<unknown> {
  if (isTauri) {
    try {
      const envelope = await invoke<ServiceEnvelope>("service_call", { call: name, args });
      if (envelope?.kind === "value") return envelope.value;
    } catch {
      // 后端尚未注册该方法时回退到 fixture；真实实现报错也应让页面可用。
    }
  }
  return fixtureFor(name);
}

function mockEvents(name: string, args: unknown[]): void {
  // 阶段 B：扫描/清理已由 Rust 引擎发真实事件，前端不再伪造。
  if (!isTauri) {
  if (name === "TaskService.Scan") {
    emitLocal("task:scan:progress", { current: "读取规则库…", done: 1, total: 4, filesChecked: 0, bytesScanned: 0 });
    window.setTimeout(() => emitLocal("task:scan:progress", { current: "测量缓存目录…", done: 3, total: 4, filesChecked: 1280, bytesScanned: 8 * 1024 ** 3 }), 90);
  }
  if (name === "TaskService.Clean" || name === "TaskService.CleanWith" || name === "CleanWorkbenchService.Clean") {
    const ids = Array.isArray(args[0]) ? (args[0] as unknown[]) : [];
    emitLocal("task:clean:start", { current: ids[0] ?? "准备清理…", done: 0, total: ids.length });
    if (ids.length > 1) {
      emitLocal("task:clean:item", { current: ids[1], done: 1, total: ids.length });
    }
  }
  }
}

export const Call = {
  ByID<T = unknown>(id: number, ...args: unknown[]): CancellablePromise<T> {
    const name = CALL_MAP[String(id)] ?? "Unknown.Call";
    return cancellable<T>(async () => {
      mockEvents(name, args);
      return (await callService(name, args)) as T;
    });
  },
};

export namespace Events {
  export interface CustomEvents {}

  /** 返回退订函数；Wails 原签名即如此。 */
  export function On(name: string, callback: (event: { data: unknown }) => void): () => void {
    if (isTauri) {
      let unlisten: (() => void) | undefined;
      let disposed = false;
      void listen<unknown>(name, (event) => callback({ data: event.payload })).then((fn) => {
        unlisten = fn;
        if (disposed) fn();
      });
      return () => {
        disposed = true;
        unlisten?.();
      };
    }
    let set = listeners.get(name);
    if (!set) {
      set = new Set();
      listeners.set(name, set);
    }
    set.add(callback);
    return () => { set?.delete(callback); };
  }

  export function Emit(name: string, payload: unknown): void {
    emitLocal(name, payload);
  }

  export function Off(name: string, callback: (event: { data: unknown }) => void): void {
    listeners.get(name)?.delete(callback);
  }
}

export const Browser = {
  async OpenURL(url: string): Promise<void> {
    if (!url) return;
    if (isTauri) {
      await openUrl(url);
      return;
    }
    window.open(url, "_blank", "noopener");
  },
};

export const Clipboard = {
  async SetText(text: string): Promise<void> {
    await navigator.clipboard.writeText(text);
  },
  async GetText(): Promise<string> {
    return navigator.clipboard.readText();
  },
};

export const Window = {
  async SetTitle(title: string): Promise<void> {
    document.title = title;
  },
};
