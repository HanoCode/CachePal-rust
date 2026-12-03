import { useCallback, useEffect, useRef, useState } from "react";
import { Events } from "@wailsio/runtime";
import { cachedAppUpdates, startAppUpdateScan, type AppUpdateInfo } from "@/services/api";

/**
 * 应用更新检查：后台异步扫描，事件逐条回填，不阻塞应用列表。
 * 订阅挂在调用方容器内；切换应用管理页签不会漏事件。
 */
export function useAppUpdates() {
  const [updates, setUpdates] = useState<AppUpdateInfo[]>([]);
  const task = useRef<string | null>(null);

  useEffect(() => {
    const unwrap = (event: any) => {
      const raw = event?.data ?? event;
      return Array.isArray(raw) ? raw[0] : raw;
    };
    const onStart = (event: any) => {
      const p = unwrap(event);
      if (p?.taskId) task.current = p.taskId;
    };
    const onItem = (event: any) => {
      const payload = unwrap(event);
      const p = payload?.progress;
      if (!p || p.taskId !== task.current || !payload.update) return;
      setUpdates((previous) => [...previous.filter((item) => item.id !== payload.update.id), payload.update as AppUpdateInfo]);
    };
    const onDone = (event: any) => {
      const payload = unwrap(event);
      const p = payload?.progress ?? payload;
      if (!p || p.taskId !== task.current) return;
      if (Array.isArray(payload?.updates)) setUpdates(payload.updates);
      task.current = null;
    };
    const offs = [
      Events.On("appmgr:updates:start", onStart),
      Events.On("appmgr:updates:item", onItem),
      Events.On("appmgr:updates:done", onDone),
    ];
    return () => { offs.forEach((off) => off?.()); };
  }, []);

  const rescan = useCallback(async () => {
    try {
      const cached = await cachedAppUpdates();
      if (cached.length > 0) setUpdates(cached);
      const id = await startAppUpdateScan();
      if (id) task.current = id;
    } catch { /* 检查失败不影响应用列表 */ }
  }, []);

  useEffect(() => { void rescan(); }, [rescan]);

  return { updates, rescan };
}
