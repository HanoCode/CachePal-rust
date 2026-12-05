import { useEffect, useState } from "react";
import { BrandMark } from "@/components/BrandMark";
import { useT } from "@/lib/i18n";

/** 启动页最长展示时间：设置即便迟迟未就绪，也不让用户对着全屏 loading 干等。 */
const MAX_HOLD_MS = 1200;
/** 最短展示时间：避免设置加载极快时启动页一闪而过。 */
const MIN_HOLD_MS = 320;

/**
 * 启动画面：设置就绪后淡出。
 *
 * 用前端遮罩而非额外系统窗口，避免与主窗口 Hidden:startInTray() 时序冲突。
 * 注意这是「装饰性」等待：设置里只有少数开关影响首屏外观，后端慢时
 * 应以默认设置先渲染界面，而不是把全屏 loading 当闸门。
 */
export function StartupSplash({ ready }: { ready: boolean }) {
  const t = useT();
  const [minElapsed, setMinElapsed] = useState(false);
  const [maxElapsed, setMaxElapsed] = useState(false);
  const [gone, setGone] = useState(false);

  useEffect(() => {
    const minId = window.setTimeout(() => setMinElapsed(true), MIN_HOLD_MS);
    const maxId = window.setTimeout(() => setMaxElapsed(true), MAX_HOLD_MS);
    return () => {
      window.clearTimeout(minId);
      window.clearTimeout(maxId);
    };
  }, []);

  // 设置就绪即刻走，超时则按默认设置先进入界面。
  const exiting = minElapsed && (ready || maxElapsed);
  useEffect(() => {
    if (!exiting) return;
    const id = window.setTimeout(() => setGone(true), 240);
    return () => window.clearTimeout(id);
  }, [exiting]);

  if (gone) return null;
  return (
    <div className={`startup-splash${exiting ? " startup-splash--exit" : ""}`}>
      <BrandMark variant="breathe" size={88} />
      <div className="startup-splash-title">CachePal</div>
      <div className="startup-splash-sub">{t("AI 缓存管家")}</div>
    </div>
  );
}
