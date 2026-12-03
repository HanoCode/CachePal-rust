import React from "react";
import ReactDOM from "react-dom/client";
const App = React.lazy(() => import("@/app/App"));
const TrayPanel = React.lazy(() => import("@/components/TrayPanel").then((m) => ({ default: m.TrayPanel })));
import { ErrorBoundary } from "@/components/ErrorBoundary";
import "@/styles/globals.css";

// 按窗口动态加载入口，托盘不下载主应用及其低频视图。
const isTrayPanel = new URLSearchParams(window.location.search).has("tray");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary><React.Suspense fallback={null}>{isTrayPanel ? <TrayPanel /> : <App />}</React.Suspense></ErrorBoundary>
  </React.StrictMode>,
);
