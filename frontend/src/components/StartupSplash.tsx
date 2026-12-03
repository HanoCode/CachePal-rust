import { useEffect, useState } from "react";
import { BrandMark } from "@/components/BrandMark";
import { useT } from "@/lib/i18n";

/**
 * 启动画面：设置就绪后淡出。最短展示 600ms，避免设置加载过快时一闪而过。
 * 用前端遮罩而非额外系统窗口，避免与主窗口 Hidden:startInTray() 时序冲突。
 */
export function StartupSplash({ ready }: { ready: boolean }) {
  const t = useT();
  const [minElapsed, setMinElapsed] = useState(false);
  const [gone, setGone] = useState(false);

  useEffect(() => {
    const id = window.setTimeout(() => setMinElapsed(true), 600);
    return () => window.clearTimeout(id);
  }, []);

  const exiting = ready && minElapsed;
  useEffect(() => {
    if (!exiting) return;
    const id = window.setTimeout(() => setGone(true), 360);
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
