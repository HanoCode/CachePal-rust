import { create } from "zustand";
import type { MachineInfo, Sample } from "../../bindings/github.com/HanoCode/CachePal/internal/core/sysstatus/models.js";
import { fetchMachineInfo, fetchSystemSnapshot } from "@/services/api";

export const useSystemStatusStore = create<{ sample: Sample | null; info: MachineInfo | null }>(() => ({ sample: null, info: null }));

let consumers = 0;
let timer: ReturnType<typeof setTimeout> | undefined;
let inFlight = false;
let infoInFlight = false;

async function refresh() {
  if (consumers === 0 || document.hidden || inFlight) return;
  inFlight = true;
  try {
    const sample = await fetchSystemSnapshot();
    if (consumers > 0) useSystemStatusStore.setState({ sample });
  } catch {
    // 单次失败保留上次真实读数，不影响后续重试。
  } finally {
    inFlight = false;
    if (consumers > 0 && !document.hidden) timer = setTimeout(() => void refresh(), 2000);
  }
}

async function loadInfo() {
  if (useSystemStatusStore.getState().info || infoInFlight) return;
  infoInFlight = true;
  try { useSystemStatusStore.setState({ info: await fetchMachineInfo() }); }
  catch { /* 下次订阅时重试静态信息。 */ }
  finally { infoInFlight = false; }
}

function onVisibilityChange() {
  clearTimeout(timer);
  if (!document.hidden) void refresh();
}

/** 每个 WebView 只运行一个采样循环；不同窗口由后端的采样 TTL 合并。 */
export function retainSystemStatus() {
  consumers++;
  if (consumers === 1) {
    document.addEventListener("visibilitychange", onVisibilityChange);
    void refresh();
    void loadInfo();
  }
  return () => {
    consumers--;
    if (consumers === 0) {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVisibilityChange);
    }
  };
}
