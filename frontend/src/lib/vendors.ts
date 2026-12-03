import type { SourceCategory } from "@/services/types";
import { t } from "@/lib/i18n";

/** 汇总页分类的展示名与排序（order 越小越靠前）。 */
export const CATEGORY_META: Record<SourceCategory, { label: string; order: number }> = {
  agent: { label: "AI Agent", order: 0 },
  devtool: { label: "开发工具", order: 1 },
  devenv: { label: "开发环境", order: 2 },
  browser: { label: "浏览器", order: 3 },
  system: { label: "系统", order: 4 },
  social: { label: "社交通讯", order: 5 },
  office: { label: "办公效率", order: 6 },
  game: { label: "游戏", order: 7 },
  diagnostic: { label: "诊断修复", order: 8 },
  other: { label: "其他", order: 9 },
};

/** 品牌显示名；未登记的 vendor 直接显示原始值。 */
export const VENDOR_LABEL: Record<string, string> = {
  claude: "Claude Code",
  codex: "Codex",
  ollama: "Ollama",
  chrome: "Chrome",
  edge: "Edge",
  firefox: "Firefox",
  npm: "npm",
  go: "Go",
  pip: "pip",
  uv: "uv",
  vscode: "VS Code",
  jetbrains: "JetBrains IDE",
  rust: "Rust（cargo / rustup）",
  sccache: "sccache",
  wechat: "微信",
  qq: "QQ",
  dingtalk: "钉钉",
  lark: "飞书",
  wps: "WPS",
  apple: "Apple",
  slack: "Slack",
  steam: "Steam",
  epic: "Epic",
  battlenet: "战网",
};

/** 已本地化的品牌 logo，覆盖规则表全部 vendor；桌面端离线可用。 */
const LOGO_VENDORS = new Set([
  "apple", "arch", "baidunetdisk", "battlenet", "bun", "canonical", "chrome", "claude",
  "cocoapods", "codebuddy", "codex", "composer", "copilot", "cursor", "debian", "dingtalk",
  "discord", "edge", "epic", "firefox", "flatpak", "go", "gradle", "homebrew",
  "huggingface", "jetbrains", "lark", "llamacpp", "lmstudio", "maven", "microsoft", "mypy",
  "nextjs", "node", "npm", "nuget", "nuxt", "ollama", "omlx", "opencode",
  "parcel", "pip", "pnpm", "poetry", "pytest", "pytorch", "qoder", "qq",
  "redhat", "ruff", "rust", "sccache", "slack", "steam", "suse", "systemd",
  "telegram", "thunder", "turborepo", "uv", "vite", "vscode", "wechat", "wecom",
  "whisper", "workbuddy", "wps", "xcode", "yarn",
]);

/** 返回 vendor 对应的 logo 地址；未登记则返回 null，界面回退为通用图标。 */
export function getVendorLogo(vendor: string): string | null {
  return LOGO_VENDORS.has(vendor) ? `/logos/${vendor}.svg` : null;
}

/** 品牌显示名，空 vendor 显示为“未归属”。 */
export function vendorLabel(vendor: string): string {
  if (!vendor) return t("未归属");
  return VENDOR_LABEL[vendor] ?? vendor;
}

/** 分类显示名。 */
export function categoryLabel(c: SourceCategory): string {
  return t(CATEGORY_META[c]?.label ?? "其他");
}
