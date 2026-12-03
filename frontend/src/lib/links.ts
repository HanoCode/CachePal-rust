import { Browser } from "@wailsio/runtime";

/** 官网地址。待确认后填入；留空时侧边栏的“官网”按钮处于禁用状态。 */
export const OFFICIAL_SITE_URL = "https://cachepal.ecod.cc";

/**
 * 用系统默认浏览器打开外部链接。
 * 桌面端通过 @wailsio/runtime 的 Browser.OpenURL 调用后端；
 * 仅在纯浏览器预览（无 Wails 运行时）时退回 window.open。
 */
export async function openExternal(url: string) {
  if (!url) return;
  try {
    await Browser.OpenURL(url);
  } catch {
    window.open(url, "_blank", "noopener");
  }
}

/** 用 Bing 搜索应用名，作为官网入口。 */
export function bingSearchUrl(query: string): string {
  const q = query.trim();
  return q ? `https://www.bing.com/search?q=${encodeURIComponent(q)}` : "";
}
