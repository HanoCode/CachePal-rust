import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "@/app/App";
import { installPerfMonitor } from "@/utils/perfMonitor";
import "@/styles/globals.css";

// 性能监控默认关闭，仅注册全局入口；?perf=1 或控制台手动开启才开始采样。
installPerfMonitor();

// 按窗口动态加载入口，托盘不下载主应用及其低频视图。
const isTrayPanel = new URLSearchParams(window.location.search).has("tray");

// 托盘面板是低频、独立的界面，保持懒加载；主窗口静态导入 App，
// 避免「index.html → main chunk → App chunk」的额外往返拖慢首帧。
const TrayPanel = isTrayPanel
  ? React.lazy(() => import("@/components/TrayPanel").then((m) => ({ default: m.TrayPanel })))
  : null;

// 先清掉 index.html 里的内联启动骨架，再挂载 React。
// 主窗口由 StartupSplash 接着接管这一帧，衔接处不会闪白或闪黑。
if (!isTrayPanel) document.getElementById("boot-splash")?.remove();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {TrayPanel ? (
      <React.Suspense fallback={<div className="min-h-full bg-[var(--bg)]" />}>
        <TrayPanel />
      </React.Suspense>
    ) : (
      <App />
    )}
  </React.StrictMode>,
);
