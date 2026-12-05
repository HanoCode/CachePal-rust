/**
 * @wailsio/runtime 兼容层。
 *
 * 原 CachePal 前端直接使用 Wails3 生成的绑定。这里保留同一套调用签名，
 * 把底层传输换成 Tauri：数字调用号 → service_call → Rust。
 *
 * 后端未实现的方法返回 NotImplemented（前端拿到 undefined/空值），
 * 不再回退到假数据——展示假数据比明确「未实现」更危险。
 */

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { open } from "@tauri-apps/plugin-dialog";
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

/**
 * 原生目录选择器：这些调用是 UI 交互，不是后端逻辑，
 * 因此在前端用 Tauri dialog 插件实现（后端不参与）。
 */
const DIALOG_CALLS = new Set([
  "LargeFilesService.SelectFolder",
  "DuplicatesService.SelectFolder",
  "InstallerService.SelectFolder",
  "CustomCleanupService.SelectFolders",
  "DiskAnalysisService.SelectFolder",
  "RuleStoreService.ChooseRulePackFile",
]);

async function callDialog(name: string): Promise<unknown> {
  if (name === "RuleStoreService.ChooseRulePackFile") {
    const picked = await open({
      directory: false, multiple: false, title: "选择规则包",
      filters: [{ name: "ZIP 文件", extensions: ["zip"] }],
    });
    return typeof picked === "string" ? picked : "";
  }
  if (name === "CustomCleanupService.SelectFolders") {
    const picked = await open({ directory: true, multiple: true, title: "选择扫描目录" });
    return Array.isArray(picked) ? picked : [];
  }
  const picked = await open({ directory: true, multiple: false, title: "选择扫描目录" });
  return typeof picked === "string" ? picked : "";
}

async function callService(name: string, args: unknown[]): Promise<unknown> {
  if (isTauri) {
    if (DIALOG_CALLS.has(name)) return callDialog(name);
    const envelope = await invoke<ServiceEnvelope>("service_call", { call: name, args });
    if (envelope?.kind === "value") return envelope.value;
    // 后端显式返回 notImplemented：调用方按「未实现」处理。
    return undefined;
  }
  // 浏览器预览（无 Tauri 后端）下用只读 fixture 展示页面骨架。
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
