/**
 * 规则商店数据缓存（stale-while-revalidate）。
 *
 * 解决「切到远程商店先看到一整块『加载中…』」：
 * - 内存缓存：一次会话内切换标签/返回页面不再重复走 IPC。
 * - localStorage 持久化：下次启动立刻有内容可渲染，同时后台拉新。
 * - 请求去重：并发调用共享同一个 in-flight Promise。
 * - 超时保护：IPC 卡住时按时返回缓存或空结果，不无限等待。
 *
 * 缓存只存展示用元数据；安装/启用等写操作后会主动失效。
 */

import { perfMonitor } from "@/utils/perfMonitor";
import {
  fetchRemotePacks,
  fetchRuleStoreStatus,
  type RemotePackInfo,
  type RuleStoreStatus,
} from "./api";

const STORAGE_KEY = "cachepal.rulestore.remote.v1";
const STATUS_KEY = "cachepal.rulestore.status.v1";

/** 远程清单视为新鲜的有效期；超出后仍可先渲染，再后台刷新。 */
export const REMOTE_PACKS_TTL_MS = 6 * 60 * 60 * 1000;
/** IPC 超时保护：超过该时长直接回退到缓存，避免按钮一直转圈。 */
const IPC_TIMEOUT_MS = 8000;

interface Cached<T> {
  data: T;
  fetchedAt: number;
}

let memoryPacks: Cached<RemotePackInfo[]> | null = null;
let memoryStatus: Cached<RuleStoreStatus> | null = null;
let inflightPacks: Promise<RemotePackInfo[]> | null = null;
let inflightStatus: Promise<RuleStoreStatus> | null = null;
const listeners = new Set<() => void>();

function notify() {
  for (const listener of listeners) listener();
}

/** 订阅缓存变化（后台刷新完成后通知视图更新）。 */
export function subscribeRuleStoreCache(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

function readStorage<T>(key: string): Cached<T> | null {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Cached<T>;
    if (!Array.isArray(parsed.data) && typeof parsed.data !== "object") return null;
    return parsed;
  } catch {
    return null;
  }
}

function writeStorage<T>(key: string, value: Cached<T>) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // 配额/隐私模式失败不影响内存缓存路径。
  }
}

/** 给 IPC 调用加超时；超时后抛错由调用方回退到缓存。 */
function withTimeout<T>(promise: Promise<T>, label: string): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`${label} 超时`)), IPC_TIMEOUT_MS);
    promise.then(
      (value) => {
        clearTimeout(timer);
        resolve(value);
      },
      (error) => {
        clearTimeout(timer);
        reject(error);
      },
    );
  });
}

/** 已缓存（可能过期）的远程包；无缓存时返回 null。同步，可用于首帧渲染。 */
export function peekRemotePacks(): RemotePackInfo[] | null {
  if (!memoryPacks) memoryPacks = readStorage<RemotePackInfo[]>(STORAGE_KEY);
  return memoryPacks?.data ?? null;
}

/** 缓存是否仍在有效期内。 */
export function remotePacksFresh(): boolean {
  if (!memoryPacks) memoryPacks = readStorage<RemotePackInfo[]>(STORAGE_KEY);
  return memoryPacks !== null && Date.now() - memoryPacks.fetchedAt < REMOTE_PACKS_TTL_MS;
}

export function peekStoreStatus(): RuleStoreStatus | null {
  if (!memoryStatus) memoryStatus = readStorage<RuleStoreStatus>(STATUS_KEY);
  return memoryStatus?.data ?? null;
}

/**
 * 取远程包列表。
 * @param refresh true 时强制走网络；否则有效缓存直接返回。
 */
export async function loadRemotePacks(refresh = false): Promise<RemotePackInfo[]> {
  if (!refresh && remotePacksFresh()) return memoryPacks!.data;
  if (inflightPacks) return inflightPacks;

  inflightPacks = (async () => {
    const startedAt = performance.now();
    try {
      const data = await withTimeout(fetchRemotePacks(refresh), "读取远程规则清单");
      perfMonitor.record(refresh ? "rulestore.refresh" : "rulestore.load", performance.now() - startedAt);
      memoryPacks = { data, fetchedAt: Date.now() };
      writeStorage(STORAGE_KEY, memoryPacks);
      notify();
      return data;
    } catch (error) {
      // 刷新失败但仍有旧缓存时，降级返回旧数据而不是清空界面。
      if (memoryPacks) return memoryPacks.data;
      throw error;
    } finally {
      inflightPacks = null;
    }
  })();

  return inflightPacks;
}

export async function loadStoreStatus(): Promise<RuleStoreStatus> {
  if (memoryStatus && Date.now() - memoryStatus.fetchedAt < REMOTE_PACKS_TTL_MS) return memoryStatus.data;
  if (inflightStatus) return inflightStatus;

  inflightStatus = (async () => {
    try {
      const data = await withTimeout(fetchRuleStoreStatus(), "读取规则商店状态");
      memoryStatus = { data, fetchedAt: Date.now() };
      writeStorage(STATUS_KEY, memoryStatus);
      notify();
      return data;
    } catch (error) {
      if (memoryStatus) return memoryStatus.data;
      throw error;
    } finally {
      inflightStatus = null;
    }
  })();

  return inflightStatus;
}

/** 安装/卸载/启用规则包后调用，让列表重新拉取安装状态。 */
export function invalidateRuleStoreCache() {
  memoryPacks = null;
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    // ignore
  }
}
