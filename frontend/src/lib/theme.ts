import { useEffect, useState } from "react";
import { useSettingsStore } from "@/stores/settingsStore";

/**
 * 主题 hook：以设置里的 theme（浅色 / 深色 / 跟随系统）为唯一来源，
 * 解析后写入 <html data-theme>，让 tokens.css 中的变量生效。
 * 顶栏切换按钮与设置页共用这一份状态，因此两处始终一致。
 */
const DARK_QUERY = "(prefers-color-scheme: dark)";

export function useTheme() {
  const theme = useSettingsStore((s) => s.settings.theme);
  const loaded = useSettingsStore((s) => s.loaded);
  const load = useSettingsStore((s) => s.load);
  const update = useSettingsStore((s) => s.update);

  // 设置原先只在设置页挂载时才加载；这里在应用启动时加载，保证首屏就使用已保存的主题。
  useEffect(() => {
    if (!loaded) void load();
  }, [loaded, load]);

  // 跟随系统时需要监听系统外观的变化。
  const [systemDark, setSystemDark] = useState(
    () => typeof window !== "undefined" && window.matchMedia(DARK_QUERY).matches,
  );
  useEffect(() => {
    const mq = window.matchMedia(DARK_QUERY);
    const onChange = () => setSystemDark(mq.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  const resolved: "light" | "dark" =
    theme === "system" ? (systemDark ? "dark" : "light") : theme === "dark" ? "dark" : "light";

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", resolved);
  }, [resolved]);

  // 顶栏按钮：在浅色与深色之间切换并写回设置（会覆盖“跟随系统”）。
  const toggle = () => update("theme", resolved === "light" ? "dark" : "light");

  return { theme: resolved, toggle };
}
