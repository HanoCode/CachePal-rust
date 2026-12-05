import { createContext, useContext, useEffect, useState, useCallback, useMemo } from "react";
import { useScrollFade } from "@/lib/useScrollFade";
import {
  Settings2,
  Eraser,
  Bell,
  SlidersHorizontal,
  RotateCcw,
  Search,
  Bot,
  ChevronDown,
  Wrench,
  Lock,
  Eye,
  EyeOff,
  Minus,
  Plus,
  X,
  CloudUpload,
  CloudDownload,
  Network,
  Copy,
  Check,
  AlertTriangle,
  Loader2,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { Settings, SourceCategory } from "@/services/types";
import { ALL_SCAN_CATEGORIES, DEFAULT_SCAN_CATEGORIES } from "@/services/types";
import { CATEGORY_META, categoryLabel } from "@/lib/vendors";
import { copyText } from "@/lib/clipboard";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { showToast } from "@/stores/toastStore";
import {
  fetchSessionSyncConfig,
  fetchSessionSyncStatus,
  saveSessionSyncConfig,
  sessionSyncPush,
  sessionSyncPull,
  exportCleanupSettings,
  previewCleanupSettingsImport,
  applyCleanupSettingsImport,
  fetchAppCatalogInfo,
  updateAppCatalog,
  resetAppCatalog,
  fetchFdaStatus,
  openPrivacySettings,
  type AppCatalogInfo,
  type FdaStatus,
} from "@/services/api";
import { SizeText } from "@/components/SizeText";
import type {
  SessionSyncDTO,
  SessionSyncStatusDTO,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services/models.js";
import {
  AiExplainService,
  WorkbenchService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import type { MCPSetupDTO } from "../../bindings/github.com/HanoCode/CachePal/internal/services/models.js";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { ModelPriceModal } from "@/components/ModelPriceModal";
import { NumberField, Segmented, Select, Switch, TagInput, TextField } from "@/components/controls";

const SECTIONS: { key: string; label: string; icon: LucideIcon }[] = [
  { key: "general", label: "通用", icon: Settings2 },
  { key: "cleaning", label: "清理", icon: Eraser },
  { key: "security", label: "安全", icon: Lock },
  { key: "performance", label: "性能", icon: SlidersHorizontal },
  { key: "ai", label: "AI 工具", icon: Bot },
  { key: "mcp", label: "AI 接入", icon: Network },
  { key: "notifications", label: "通知", icon: Bell },
  { key: "advanced", label: "高级", icon: SlidersHorizontal },
  { key: "sysmaint", label: "系统维护", icon: Wrench },
];

/** 全局设置项检索索引：title/desc 与下方 Row 保持一致，点击结果跳到对应分区。 */
const SETTING_INDEX: { section: string; title: string; desc: string }[] = [
  { section: "general", title: "主题", desc: "选择浅色或深色外观，跟随系统会自动切换" },
  { section: "general", title: "语言", desc: "界面显示语言，更改后立即生效" },
  { section: "general", title: "光标光晕", desc: "跟随鼠标的柔和光晕；关闭后减少视觉干扰，也更省电" },
  { section: "general", title: "自动检查更新", desc: "每天检查一次新版本，发现后自动下载，重启即可更新" },
  { section: "general", title: "点击关闭按钮时", desc: "关闭窗口是隐藏到托盘还是退出应用" },
  { section: "general", title: "开机自动启动", desc: "登录后在后台常驻托盘，不自动弹出主窗口" },
  { section: "general", title: "启动后自动扫描", desc: "打开应用时在后台跑一次只读扫描，结果不落盘也不会自动清理" },
  { section: "general", title: "清理前检查生产文件", desc: "清理涉及工作目录时，先用 git/构建文件做一次只读确认，避免误删未提交改动" },
  { section: "security", title: "云盘同步根保护", desc: "iCloud / OneDrive / Dropbox / 坚果云 的同步目录，默认受保护" },
  { section: "security", title: "用户目录保护", desc: "Desktop / Documents / Downloads，除非开启「允许用户目录清理」" },
  { section: "security", title: "允许用户目录清理", desc: "开启前需确认风险；确认后 Desktop / Documents / Downloads 将纳入扫描与清理范围" },
  { section: "security", title: "自定义保护名称", desc: "额外的 basename 或扩展名 deny glob（回车或点添加）" },
  { section: "security", title: "自定义保护扩展名", desc: "额外的文件扩展名 deny glob（回车或点添加，不含点）" },
  { section: "cleaning", title: "默认删除方式", desc: "永久删除不可恢复，建议默认用废纸篓（§3.3）" },
  { section: "cleaning", title: "保留最近使用项", desc: "最近 N 天内使用过的缓存不会被推荐清理" },
  { section: "cleaning", title: "扫描历史记录数", desc: "每次扫描都记录到清理历史页底部，0 = 不记录" },
  { section: "cleaning", title: "扫描趋势差分", desc: "默认开；只读持久化每次扫描的大小，在概览展示 7/30 天增长榜，不自动删除" },
  { section: "cleaning", title: "启用定时清理", desc: "按计划自动清理可再生缓存项，不会触碰会话数据" },
  { section: "cleaning", title: "清理频率", desc: "" },
  { section: "performance", title: "启用性能门禁", desc: "当剩余磁盘空间、CPU 负载或内存不足时拒绝扫描与清理" },
  { section: "performance", title: "扫描最低剩余(GB)", desc: "扫描前剩余磁盘小于此值则拒扫，默认 5 GB" },
  { section: "performance", title: "清理最低剩余(GB)", desc: "清理前剩余磁盘小于此值则拒清，默认 2 GB" },
  { section: "performance", title: "CPU 负载阈值", desc: "系统负载高于此值则拒扫，默认 4.0" },
  { section: "performance", title: "最低可用内存(GB)", desc: "可用内存低于此值则拒扫，默认 1.0 GB" },
  { section: "performance", title: "检查批次大小", desc: "扫描时分批检查的文件数，默认 50" },
  { section: "performance", title: "检查间隔(ms)", desc: "性能检查间隔，默认 1000ms" },
  { section: "ai", title: "启用 AI 解释", desc: "使用 LLM 生成四要素解释（what/purpose/risk/keepImpact），仅供展示不作决策" },
  { section: "ai", title: "提供商", desc: "选择 AI 服务提供商" },
  { section: "ai", title: "Base URL", desc: "OpenAI 兼容服务地址，Ollama 保持默认即可" },
  { section: "ai", title: "模型名称", desc: "例如：qwen2.5:7b, deepseek/deepseek-v4-flash" },
  { section: "ai", title: "API Key", desc: "仅使用 OpenAI 兼容端点时需要；只保存在本机设置中" },
  { section: "ai", title: "连接测试", desc: "" },
  { section: "ai", title: "高级设置", desc: "推理模式、采样参数与自定义请求头" },
  { section: "ai", title: "推理模式", desc: "关闭推理时向兼容服务商发送 thinking/enable_thinking=false" },
  { section: "ai", title: "温度", desc: "0-2；点击数值恢复服务商默认" },
  { section: "ai", title: "Max Tokens", desc: "单次响应上限；点击数值恢复服务商默认" },
  { section: "ai", title: "超时时间", desc: "毫秒为单位，默认 8000" },
  { section: "ai", title: "批次大小", desc: "每次扫描批量解释的条目上限，默认 20" },
  { section: "ai", title: "自定义请求头", desc: "值支持 {uuid} 与 {timestamp} 占位符，每次请求展开一次" },
  { section: "ai", title: "启用会话归档", desc: "超出保留期的会话先 gzip 归档到冷目录，原件删除仍走回收站；归档目录不会被任何规则扫描。默认开" },
  { section: "ai", title: "最大保留天数", desc: "会话创建超过该天数才可能归档；Codex 默认 14 天，其他 30 天" },
  { section: "ai", title: "不活跃天数", desc: "会话最后活动超过该天数才归档，与保留天数同时满足" },
  { section: "ai", title: "每工具保留会话数", desc: "超出数量时归档最旧的会话" },
  { section: "ai", title: "启用旧文件归档", desc: "桌面/文档/下载中长期未修改的文件压缩到受保护冷目录；只生成副本，不删除原文件。默认开" },
  { section: "ai", title: "未修改天数", desc: "超过该天数未修改的普通文件才进入归档预览，默认 90" },
  { section: "ai", title: "启用相似媒体检测", desc: "检测并分组相似的图片和视频文件，默认开" },
  { section: "ai", title: "相似度阈值", desc: "0-1 之间，数值越高匹配越严格；默认 0.92" },
  { section: "ai", title: "扫描上限", desc: "最多扫描文件数，默认 5000" },
  { section: "ai", title: "启用应用残留扫描", desc: "检测卸载后遗留的支持文件、缓存和偏好设置，默认开" },
  { section: "ai", title: "启用技能管理", desc: "在侧栏「技能」页列出各 AI 工具技能目录中的技能，支持移除（进回收站）" },
  { section: "ai", title: "自动检查更新", desc: "打开技能页时自动在后台检查技能更新，默认开" },
  { section: "ai", title: "久未使用窗口", desc: "技能清单按调用证据判断「久未使用」的最短天数；窗口过短容易误判" },
  { section: "notifications", title: "清理完成后通知", desc: "后台清理结束或任务失败时弹出系统通知" },
  { section: "notifications", title: "低磁盘提醒阈值", desc: "可用空间低于该值时提醒扫描" },
  { section: "sysmaint", title: "托盘显示磁盘余量", desc: "托盘菜单每秒展示磁盘可用空间与占用条，仅文案变化时刷新，空闲零开销" },
  { section: "sysmaint", title: "进程管理", desc: "列出正在运行的进程，可结束当前用户的进程；结束 AI agent 进程前会额外确认" },
  { section: "sysmaint", title: "开机启动项", desc: "列出用户级开机启动项，可禁用/启用（macOS）；Windows 为只读查看" },
  { section: "sysmaint", title: "应用卸载", desc: "应用本体 + 12 类残留一并列清单，勾选后进回收站；系统应用不可卸载" },
  { section: "sysmaint", title: "数据来源", desc: "软件信息库的 macOS / Windows 软件记录数与已知残留路径数；简介已译为中文" },
  { section: "sysmaint", title: "数据包地址", desc: "软件信息库的更新地址，默认指向本仓库；下载必须通过 SHA-256 校验" },
  { section: "sysmaint", title: "注册表清理（Windows）", desc: "只扫文件关联残留，铁证条件全部满足才列出；删除前自动导出 .reg 备份" },
  { section: "sysmaint", title: "右键菜单清理（Windows）", desc: "扫描注册表中指向已卸载软件的失效右键菜单项；三态判定，删除前自动导出 .reg 备份" },
  { section: "sysmaint", title: "系统瘦身（Windows）", desc: "测量休眠文件与 WinSxS 占用，只提供官方命令（powercfg / DISM），不代为执行" },
  { section: "sysmaint", title: "大文件清理", desc: "扫描所选目录中 ≥50MB 的文件，勾选后移入回收站；阈值可随时重过滤，不重扫" },
  { section: "sysmaint", title: "重复文件清理", desc: "按内容两段哈希找完全相同的副本，每组至少保留一份；APFS 克隆与硬链接按真实可释放量提示" },
  { section: "sysmaint", title: "磁盘空间分析", desc: "du 语义只读扫描任意文件夹：treemap 空间分布 + 快照对比空间变化；条目可入回收站，可撤销" },
  { section: "advanced", title: "启用残留扫描", desc: "默认关；只列出卸载后遗留的目录，按风险分档，全部默认不勾，Group Containers 等仅审核" },
  { section: "advanced", title: "清理确认策略", desc: "控制点击清理前是否弹出清单确认（§3.3）" },
  { section: "advanced", title: "扫描的缓存分类", desc: "未勾选的分类不参与扫描，至少保留一个" },
  { section: "advanced", title: "扫描系统级缓存", desc: "需先勾选「系统」分类，再开启此开关扫描需管理员权限的目录" },
  { section: "advanced", title: "添加规则 ID", desc: "输入规则 ID 后不再扫描该项" },
  { section: "advanced", title: "规则清单地址", desc: "远程规则商店 registry.json 地址，留空使用缓存或内置空清单" },
  { section: "advanced", title: "允许修改内置规则", desc: "默认关；开启后内置规则可在规则商店编辑，修改以同 ID 覆盖文件保存；远程包也仅在开启时可覆盖内置" },
];

/** MCP 工具清单与用途；顺序与后端 toolDefs 一致。 */
const MCP_TOOLS: { name: string; usage: string }[] = [
  { name: "scan", usage: "只读扫描，列出可清理缓存的大小、风险与再生成本" },
  { name: "plan", usage: "只读生成清理计划与 planToken；非安全项清理必需" },
  { name: "explain", usage: "只读解释某规则为何安全或有风险，含重建代价与登录态影响" },
  { name: "clean", usage: "唯一会删除的工具；移到废纸篓。需 confirm=true、planToken 与下方「删除授权」，敏感与模型项永不执行" },
  { name: "rules", usage: "查看内置规则清单，或 lint 检查规则健康度、stats 看命中率" },
  { name: "projects", usage: "按项目分组构建缓存并附 git 状态，判断哪些仓库可安全清理" },
  { name: "attribution", usage: "磁盘空间归因：可回收 / 锁定 / 未归因" },
  { name: "history", usage: "近期扫描摘要与仍可撤销的清理任务" },
];

/** 可直接复制给 agent 的自然语言提问示例。 */
const MCP_PROMPT_EXAMPLES = [
  "扫描一下我的缓存，列出占用最大的前 20 项，并说明各自能不能安全删除。",
  "帮我腾出 5GB 空间：先生成只含安全项的清理计划，把计划里的项目逐个解释一遍再动手。",
  "哪些项目构建缓存现在可以安全清理？先看 git 状态，有未提交改动的跳过。",
  "我的磁盘空间都去哪了？哪些是 CachePal 能解释的，哪些解释不了？",
  "上次清理的任务还能撤销吗？把历史列出来。",
];

/**
 * 与后端 explain.ValidateEndpoint 同一口径的前端预检：公网 http 会让 API Key
 * 明文外发，回环地址允许 http（本地 Ollama）。后端仍会二次拒绝，这里只负责
 * 让用户在保存前看到原因。
 */
function aiEndpointProblem(raw: string): string {
  const v = raw.trim();
  if (!v) return "";
  let u: URL;
  try {
    u = new URL(v);
  } catch {
    return "地址格式无效，需要包含 scheme 与主机名";
  }
  if (u.username || u.password) return "地址中不能包含用户名或密码";
  if (u.protocol === "https:") return "";
  if (u.protocol !== "http:") return "只支持 http / https 地址";
  const host = u.hostname.replace(/^\[|\]$/g, "").toLowerCase();
  const loopback =
    host === "localhost" || host === "::1" || /^127(\.\d{1,3}){3}$/.test(host);
  return loopback ? "" : "公网地址必须使用 HTTPS，否则 API Key 会被明文发送";
}

/** 扫描分类说明文案的键；渲染时交给 t()，语言切换即时生效。 */
const CATEGORY_HELP_KEY: Record<SourceCategory, string> = {
  agent: "AI Agent 日志、运行缓存与本地模型（模型仅测量）",
  devtool: "IDE / 编辑器缓存（VS Code、Cursor、JetBrains）",
  devenv: "包管理器与构建缓存（npm、Go、Rust 等）",
  browser: "Chrome / Edge / Firefox 浏览器缓存",
  system: "系统目录缓存，部分项需管理员权限",
  social: "微信 / QQ / 钉钉 / 飞书等聊天工具的缓存",
  office: "WPS / Office / 邮件客户端等办公应用的缓存",
  game: "Steam / Epic 等游戏平台与游戏缓存",
  diagnostic: "图标 / 预览 / 字体缓存诊断修复，不是空间清理；默认关闭",
  other: "自定义规则与未归类缓存",
};
const SCAN_CATEGORY_OPTIONS = [...ALL_SCAN_CATEGORIES].sort(
  (a, b) => CATEGORY_META[a].order - CATEGORY_META[b].order,
);

/** 搜索结果跳转时短暂高亮目标行；用 context 避免给每个 Row 透传 props。 */
const HighlightContext = createContext<string | null>(null);

/** A labeled row: title + description on the left, control on the right. */
function Row({
  title,
  description,
  children,
  stack = false,
}: {
  title: string;
  description?: string;
  children: React.ReactNode;
  stack?: boolean;
}) {
  const highlightTitle = useContext(HighlightContext);
  return (
    <div data-setting-row data-setting-label={title} className={`flex min-h-[var(--row-h-lg)] px-5 py-3.5 ${stack ? "flex-col gap-3" : "items-center justify-between gap-6"} ${highlightTitle === title ? "bg-accent-soft" : ""}`}>
      <div className={stack ? "w-full" : "min-w-0 flex-1"}>
        <div className="text-md">{title}</div>
        {description && <div className="mt-0.5 text-xs text-text-muted">{description}</div>}
      </div>
      <div className={stack ? "w-full" : "shrink-0"}>{children}</div>
    </div>
  );
}

/** Card with a section title above a bordered control group (SkillHub style:
    white card, hairline border, soft shadow, rounded-xl group). */
function Card({ title, description, children }: { title: string; description?: string; children: React.ReactNode }) {
  return (
    <section className="mb-6">
      <h2 className="mb-2 px-1 text-sm font-medium text-text-secondary">{title}</h2>
      {description && <p className="mb-2 px-1 text-xs text-text-muted">{description}</p>}
      <div className="card divide-y divide-border overflow-hidden rounded-xl">
        {children}
      </div>
    </section>
  );
}

type SyncMsg = { kind: "ok" | "err"; text: string };

/** 把一次推送/拉取的结果 DTO 压成一行摘要。 */
function syncSummary(
  t: (s: string) => string,
  parts: { label: string; n: number }[],
): string {
  const hit = parts.filter((p) => p.n > 0).map((p) => `${t(p.label)} ${p.n}`);
  return hit.length > 0 ? hit.join(" · ") : t("无变化");
}

function errText(e: unknown): string {
  const raw = e instanceof Error ? e.message : String(e);
  return raw.length > 200 ? raw.slice(0, 200) + "…" : raw;
}

/** 会话同步卡片：配置同步目录与口令，推送/拉取本机 AI 会话。
    推送增量加密上传，拉取只补缺不覆盖；配置存 ~/.cachepal/sync.json（0600）。 */
function SessionSyncCard() {
  const t = useT();
  const [cfg, setCfg] = useState<SessionSyncDTO | null>(null);
  const [status, setStatus] = useState<SessionSyncStatusDTO | null>(null);
  const [target, setTarget] = useState("");
  const [pass, setPass] = useState("");
  const [showPass, setShowPass] = useState(false);
  const [busy, setBusy] = useState<"" | "save" | "push" | "pull">("");
  const [msg, setMsg] = useState<SyncMsg | null>(null);

  const reload = useCallback(async () => {
    const [c, s] = await Promise.all([
      fetchSessionSyncConfig(),
      fetchSessionSyncStatus(),
    ]);
    setCfg(c as SessionSyncDTO);
    setStatus(s as SessionSyncStatusDTO);
    setTarget((c as SessionSyncDTO)?.target ?? "");
  }, []);
  useEffect(() => {
    void reload();
  }, [reload]);

  const save = async () => {
    if (!target.trim()) return;
    setBusy("save");
    setMsg(null);
    try {
      await saveSessionSyncConfig(target.trim(), pass);
      setPass("");
      await reload();
      setMsg({ kind: "ok", text: t("已保存同步配置") });
    } catch (e) {
      setMsg({ kind: "err", text: t("保存失败") + ": " + errText(e) });
    } finally {
      setBusy("");
    }
  };

  const push = async () => {
    setBusy("push");
    setMsg(null);
    try {
      const r = await sessionSyncPush();
      const text = syncSummary(t, [
        { label: "已推送", n: r.pushed?.length ?? 0 },
        { label: "已跳过", n: r.skipped?.length ?? 0 },
        { label: "冲突留档", n: r.conflicts?.length ?? 0 },
        { label: "失败", n: r.errors?.length ?? 0 },
      ]);
      setMsg({ kind: (r.errors?.length ?? 0) > 0 ? "err" : "ok", text });
      await reload();
    } catch (e) {
      setMsg({ kind: "err", text: t("推送失败") + ": " + errText(e) });
    } finally {
      setBusy("");
    }
  };

  const pull = async () => {
    setBusy("pull");
    setMsg(null);
    try {
      const r = await sessionSyncPull();
      const text = syncSummary(t, [
        { label: "已拉回", n: r.restored?.length ?? 0 },
        { label: "已跳过", n: r.skipped?.length ?? 0 },
        { label: "失败", n: r.errors?.length ?? 0 },
      ]);
      setMsg({ kind: (r.errors?.length ?? 0) > 0 ? "err" : "ok", text });
    } catch (e) {
      setMsg({ kind: "err", text: t("拉取失败") + ": " + errText(e) });
    }
  };

  const local = status?.local;
  const remote = status?.remote;

  return (
    <Card
      title={t("会话同步")}
      description={t(
        "把 Claude Code / Codex 会话加密备份到同步盘目录，其他设备可拉回使用。云端只见密文",
      )}
    >
      <Row title={t("同步目录")} description={t("iCloud / 坚果云等同步盘内的一个文件夹")}>
        <div className="flex items-center gap-2">
          <TextField
            label={t("同步目录")}
            value={target}
            onChange={setTarget}
            placeholder="~/Library/Mobile Documents/…/CachePal"
            className="w-72"
          />
        </div>
      </Row>
      <Row title={t("加密口令")} description={t("口令不回传明文；换设备拉取时需输入同一口令")}>
        <div className="flex items-center gap-2">
          <div className="relative">
            <TextField
              label={t("加密口令")}
              type={showPass ? "text" : "password"}
              value={pass}
              onChange={setPass}
              placeholder={cfg?.passphraseSet ? t("已设置（输入可更换）") : t("设置口令")}
              className="w-48 pr-8"
            />
            <button
              type="button"
              aria-label={showPass ? t("隐藏口令") : t("显示口令")}
              onClick={() => setShowPass((v) => !v)}
              className="absolute right-2 top-1/2 z-10 -translate-y-1/2 text-text-muted hover:text-text"
            >
              {showPass ? <EyeOff size={14} /> : <Eye size={14} />}
            </button>
          </div>
          <Button variant="primary" onClick={save} disabled={busy !== "" || !target.trim()}>
            {t("保存配置")}
          </Button>
        </div>
      </Row>
      {status && (
        <Row
          title={t("同步状态")}
          description={
            status.configured
              ? (cfg?.passphraseSet ? t("口令已设置") : t("未设置口令"))
              : t("尚未配置")
          }
        >
          <div className="text-xs text-text-muted">
            <div>
              {t("本机")}:{" "}
              <SizeText bytes={local?.bytes ?? 0} /> · {local?.count ?? 0} {t("个")}
            </div>
            <div>
              {t("同步库")}:{" "}
              {remote?.hasStore ? (
                <>
                  <SizeText bytes={remote.bytes} /> · {remote.count} {t("个")}
                </>
              ) : (
                t("暂无备份")
              )}
            </div>
          </div>
        </Row>
      )}
      <Row title={t("操作")} description={t("推送增量加密上传；拉取只补缺，不覆盖本机已有会话")}>
        <div className="flex items-center gap-2">
          <Button
            icon={CloudUpload}
            onClick={push}
            disabled={busy !== "" || !cfg?.configured}
          >
            {busy === "push" ? t("推送中…") : t("推送会话")}
          </Button>
          <Button
            icon={CloudDownload}
            onClick={pull}
            disabled={busy !== "" || !cfg?.configured}
          >
            {busy === "pull" ? t("拉取中…") : t("拉取会话")}
          </Button>
        </div>
      </Row>
      {msg && (
        <div
          className={`px-5 py-2.5 text-xs ${
            msg.kind === "ok" ? "text-text-secondary" : "text-destructive"
          }`}
        >
          {msg.text}
        </div>
      )}
    </Card>
  );
}

export function SettingsView({ initialSection = "general" }: { initialSection?: string } = {}) {
  const scrollRef = useScrollFade<HTMLDivElement>();
  const { settings, loaded, load, update, save, reset } = useSettingsStore();
  const t = useT();
  const [section, setSection] = useState(initialSection);
  // MCP 接入配置只读；进入该分区时加载一次，失败时显示明确提示而不是空白。
  const [mcpSetup, setMcpSetup] = useState<MCPSetupDTO | null>(null);
  const [mcpError, setMcpError] = useState("");
  const [copied, setCopied] = useState("");
  // MCP 删除授权：默认关闭。开启前二次确认，开启后 agent 才能调用 clean。
  const [mcpGrantOpen, setMcpGrantOpen] = useState(false);
  const [mcpGrantBusy, setMcpGrantBusy] = useState(false);
  useEffect(() => {
    if (section !== "mcp") return;
    let alive = true;
    WorkbenchService.MCPSetup()
      .then((v) => { if (alive) setMcpSetup(v); })
      .catch((e) => { if (alive) setMcpError(String(e)); });
    return () => { alive = false; };
  }, [section]);
  const copyMcp = (key: string, text: string) => {
    void copyText(text).then((ok) => {
      if (ok) {
        setCopied(key);
        window.setTimeout(() => setCopied(""), 1500);
      } else {
        setMcpError("复制失败，请手动选中文本复制");
      }
    });
  };
  const setMcpDelete = (enable: boolean) => {
    setMcpGrantBusy(true);
    const call = enable
      ? WorkbenchService.EnableMCPDelete(null, 0, 24)
      : WorkbenchService.DisableMCPDelete();
    call
      .then((v) => {
        setMcpSetup(v);
        setMcpGrantOpen(false);
        showToast(
          enable
            ? t("已授权 MCP 删除，请重新复制客户端配置并重启 agent")
            : t("已撤销 MCP 删除授权"),
          "success",
        );
      })
      .catch((e) => setMcpError(String(e)))
      .finally(() => setMcpGrantBusy(false));
  };
  const [ruleEditConfirm, setRuleEditConfirm] = useState(false);
  // 用户目录清理授权确认：开启前弹窗说明风险并引导 FDA，确认后才写入设置。
  const [userDirAuthOpen, setUserDirAuthOpen] = useState(false);
  const [fdaStatus, setFdaStatus] = useState<FdaStatus | null>(null);
  useEffect(() => {
    if (!userDirAuthOpen) return;
    let alive = true;
    void fetchFdaStatus().then((s) => { if (alive) setFdaStatus(s); }).catch(() => {});
    return () => { alive = false; };
  }, [userDirAuthOpen]);
  // 模型价格弹窗：单价只用于本地 token 用量估算，不参与清理决策。
  const [modelPriceOpen, setModelPriceOpen] = useState(false);
  const [transferPreview, setTransferPreview] = useState<Awaited<ReturnType<typeof previewCleanupSettingsImport>> | null>(null);
  // 软件信息库：状态（记录数 / 来源 / 校验值）与在线更新进度。
  const [catalogInfo, setCatalogInfo] = useState<AppCatalogInfo | null>(null);
  const [catalogBusy, setCatalogBusy] = useState(false);
  useEffect(() => {
    void fetchAppCatalogInfo().then(setCatalogInfo).catch(() => setCatalogInfo(null));
  }, []);
  // AI 设置：API Key 显隐、高级设置折叠、连接测试状态。
  const [showAIKey, setShowAIKey] = useState(false);
  const [aiAdvanced, setAIAdvanced] = useState(false);
  const [aiTest, setAITest] = useState<{ state: "idle" | "testing" | "ok" | "fail"; msg: string }>({
    state: "idle",
    msg: "",
  });
  const [aiSave, setAISave] = useState<{ state: "idle" | "saving" | "ok" | "fail"; msg: string }>({
    state: "idle",
    msg: "",
  });
  useEffect(() => {
    if (aiSave.state !== "ok") return;
    const timer = window.setTimeout(() => setAISave({ state: "idle", msg: "" }), 1500);
    return () => window.clearTimeout(timer);
  }, [aiSave.state]);
  useEffect(() => {
    if (!loaded) void load();
  }, [loaded, load]);

  // 左侧栏顶部搜索：跨分区匹配设置项标题/描述，结果点击后跳转并高亮目标行。
  const [searchQuery, setSearchQuery] = useState("");
  const [highlightTitle, setHighlightTitle] = useState<string | null>(null);
  const searchResults = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return [];
    return SETTING_INDEX.filter((item) =>
      `${item.title} ${item.desc} ${SECTIONS.find((s) => s.key === item.section)?.label ?? ""}`
        .toLowerCase()
        .includes(q)
    ).slice(0, 12);
  }, [searchQuery]);

  useEffect(() => {
    if (!highlightTitle) return;
    const timer = window.setTimeout(() => {
      const row = Array.from(document.querySelectorAll<HTMLElement>("[data-setting-row]")).find(
        (el) => el.dataset.settingLabel === highlightTitle
      );
      row?.scrollIntoView({ block: "center", behavior: "smooth" });
    }, 50);
    const clear = window.setTimeout(() => setHighlightTitle(null), 1800);
    return () => {
      window.clearTimeout(timer);
      window.clearTimeout(clear);
    };
  }, [highlightTitle, section]);

  if (!loaded) {
    return <div className="flex flex-1 items-center justify-center text-text-muted">加载设置…</div>;
  }

  const set = <K extends keyof Settings>(key: K) => (v: Settings[K]) => update(key, v);

  // AI 设置区：自动保存仍逐字段触发，但状态与失败原因在区内可见。
  const setAI = <K extends keyof Settings>(key: K) => (v: Settings[K]) => {
    setAISave({ state: "saving", msg: "" });
    void update(key, v).then(
      () => setAISave({ state: "ok", msg: "" }),
      (err) => setAISave({ state: "fail", msg: err instanceof Error ? err.message : t("保存失败") }),
    );
  };
  const saveAI = () => {
    setAISave({ state: "saving", msg: "" });
    void save().then(
      () => setAISave({ state: "ok", msg: "" }),
      (err) => setAISave({ state: "fail", msg: err instanceof Error ? err.message : t("保存失败") }),
    );
  };

  // 在线更新软件信息库：下载后必须通过 SHA-256 校验才生效，失败保留原数据。
  const runCatalogUpdate = async () => {
    setCatalogBusy(true);
    try {
      setCatalogInfo(await updateAppCatalog());
      showToast("软件信息库已更新", "success");
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setCatalogBusy(false);
    }
  };
  const runCatalogReset = async () => {
    setCatalogBusy(true);
    try {
      setCatalogInfo(await resetAppCatalog());
      showToast("已恢复内置软件信息库", "info");
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setCatalogBusy(false);
    }
  };

  const jumpToSetting = (item: { section: string; title: string }) => {
    setSection(item.section);
    setSearchQuery("");
    setHighlightTitle(item.title);
  };

  const selectedCategories = settings.scanCategories?.length ? settings.scanCategories : ALL_SCAN_CATEGORIES;
  const toggleCategory = (key: SourceCategory, checked: boolean) => {
    const next = checked
      ? ALL_SCAN_CATEGORIES.filter((c) => c === key || selectedCategories.includes(c))
      : selectedCategories.filter((c) => c !== key);
    // 后端把空数组视为「不限制」，UI 必须至少保留一类，避免误回到全类型扫描。
    if (next.length === 0) return;
    update("scanCategories", next);
  };

  return (
    <div className="flex min-h-0 flex-1">
      {/* Secondary nav */}
      <nav className="flex w-44 shrink-0 flex-col gap-0.5 border-r border-border p-3">
        {/* 全局设置项搜索：匹配标题/描述/分区名，结果点击跳转并高亮。 */}
        <div className="relative z-20 mb-3">
          <div className="relative">
            <Search size={14} className="pointer-events-none absolute left-2.5 top-1/2 z-10 -translate-y-1/2 text-text-muted" aria-hidden="true" />
            <input
              type="search"
              aria-label="搜索设置项"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") setSearchQuery("");
              }}
              placeholder="搜索设置项…"
              className="focus-ring interactive h-[var(--control-h)] w-full rounded-lg border border-border bg-surface pl-8 pr-9 text-xs text-text shadow-sm placeholder:text-text-muted focus:border-border-strong [&::-webkit-search-cancel-button]:hidden"
            />
            {searchQuery && (
              <button
                type="button"
                aria-label="清空搜索"
                onClick={() => setSearchQuery("")}
                className="focus-ring interactive absolute right-2 top-1/2 z-10 inline-flex h-6 w-6 -translate-y-1/2 items-center justify-center rounded-full text-text-muted hover:bg-surface-2 hover:text-text"
              >
                <X size={13} />
              </button>
            )}
          </div>
          {searchQuery.trim() && (
            <div
              className="dialog-surface absolute left-0 right-0 top-full mt-1 max-h-72 overflow-auto rounded-lg border border-border bg-surface p-1"
              style={{ boxShadow: "var(--shadow-pop)" }}
            >
              {searchResults.length === 0 ? (
                <div className="px-2 py-4 text-center text-xs text-text-muted">没有匹配的设置项</div>
              ) : (
                searchResults.map((item) => (
                  <button
                    key={`${item.section}-${item.title}`}
                    type="button"
                    onClick={() => jumpToSetting(item)}
                    className="focus-ring interactive flex w-full flex-col items-start gap-0.5 rounded-md px-2 py-2 text-left hover:bg-surface-2"
                  >
                    <span className="w-full truncate text-xs text-text">{item.title}</span>
                    <span className="line-clamp-1 w-full text-2xs text-text-muted">
                      {SECTIONS.find((s) => s.key === item.section)?.label}
                      {item.desc ? ` · ${item.desc}` : ""}
                    </span>
                  </button>
                ))
              )}
            </div>
          )}
        </div>

        {SECTIONS.map(({ key, label, icon: Icon }) => (
          <button
            key={key}
            type="button"
            onClick={() => setSection(key)}
            className={`icon-tilt focus-ring interactive flex h-[var(--control-h-lg)] items-center gap-2 rounded-lg px-3 text-sm ${
              section === key
                ? "bg-accent-soft font-medium text-accent"
                : "text-text-secondary hover:bg-surface-2 hover:text-text"
            }`}
          >
            <Icon size={15} />
            {label}
          </button>
        ))}
        <div className="flex-1" />
        <Button variant="ghost" icon={RotateCcw} size="sm" onClick={reset}>
          恢复默认
        </Button>
      </nav>

      {/* Panel（在模态弹窗内随容器宽度自适应） */}
      <div ref={scrollRef} className="scroll-fade flex-1 overflow-auto p-6">
        <div className="mx-auto max-w-[680px]">
          <HighlightContext.Provider value={highlightTitle}>
          {/* ── 通用 ────────────────────────────────────────────────────────── */}
          {section === "general" && (
            <>
              <h1 className="mb-5 text-lg font-semibold">通用</h1>
              <Card title="外观">
                <Row title="主题" description="选择浅色或深色外观，跟随系统会自动切换">
                  <Segmented
                    label="主题"
                    value={settings.theme}
                    onChange={set("theme")}
                    options={[
                      { value: "light", label: "浅色" },
                      { value: "dark", label: "深色" },
                      { value: "system", label: "跟随系统" },
                    ]}
                  />
                </Row>
                <Row title="语言" description="界面显示语言，更改后立即生效">
                  <Select
                    label="语言"
                    value={settings.language}
                    onChange={set("language")}
                    options={[
                      { value: "zh-CN", label: "简体中文" },
                      { value: "en", label: "English" },
                    ]}
                  />
                </Row>
                <Row
                  title="光标光晕"
                  description="跟随鼠标的柔和光晕；关闭后减少视觉干扰，也更省电"
                >
                  <Switch
                    checked={settings.mouseHaloEnabled}
                    onChange={set("mouseHaloEnabled")}
                    label="启用光标光晕"
                  />
                </Row>
              </Card>
              <Card title="更新">
                <Row title="自动检查更新" description="每天检查一次新版本，发现后自动下载，重启即可更新">
                  <Switch
                    checked={settings.autoCheckUpdates}
                    onChange={set("autoCheckUpdates")}
                    label="自动检查更新"
                  />
                </Row>
              </Card>
              <Card title="窗口">
                <Row title="点击关闭按钮时" description="关闭窗口是隐藏到托盘还是退出应用">
                  <Segmented
                    label="关闭行为"
                    value={settings.closeAction}
                    onChange={set("closeAction")}
                    options={[
                      { value: "tray", label: "最小化到托盘" },
                      { value: "quit", label: "退出" },
                    ]}
                  />
                </Row>
                <Row title="开机自动启动" description="登录后在后台常驻托盘，不自动弹出主窗口">
                  <Switch
                    checked={settings.autoStart}
                    onChange={set("autoStart")}
                    label="开机自动启动"
                  />
                </Row>
              </Card>
              <Card title="启动与隐私">
                <Row title="启动后自动扫描" description="打开应用时在后台跑一次只读扫描，结果不落盘也不会自动清理">
                  <Switch
                    checked={settings.autoScanOnLaunch}
                    onChange={set("autoScanOnLaunch")}
                    label="启动后自动扫描"
                  />
                </Row>
                <Row
                  title="清理前检查生产文件"
                  description="清理涉及工作目录时，先用 git/构建文件做一次只读确认，避免误删未提交改动"
                >
                  <Switch
                    checked={settings.refCheckEnabled}
                    onChange={set("refCheckEnabled")}
                    label="清理前检查生产文件"
                  />
                </Row>
              </Card>
            </>
          )}

          {/* ── 清理 ────────────────────────────────────────────────────────── */}
          {section === "security" && (
            <>
              <h1 className="mb-5 text-lg font-semibold">安全</h1>

              <Card title="系统级红线保护">
                <Row title="云盘同步根保护" description="iCloud / OneDrive / Dropbox / 坚果云 的同步目录，默认受保护">
                  <Switch
                    checked={settings.cloudSyncProtected}
                    onChange={set("cloudSyncProtected")}
                    label="启用云盘同步根保护"
                  />
                </Row>

                <Row title="用户目录保护" description="Desktop / Documents / Downloads，除非开启「允许用户目录清理」">
                  <Switch
                    checked={settings.userDirsProtected}
                    onChange={set("userDirsProtected")}
                    label="启用用户目录保护"
                  />
                </Row>

                <Row title="允许用户目录清理" description="开启前需确认风险；确认后 Desktop / Documents / Downloads 将纳入扫描与清理范围">
                  <Switch
                    checked={settings.allowUserDirsCleanup}
                    onChange={(v) => {
                      // 仅「开启」需要授权确认；关闭直接生效。
                      if (v && !settings.allowUserDirsCleanup) setUserDirAuthOpen(true);
                      else update("allowUserDirsCleanup", v);
                    }}
                    label="允许用户目录清理"
                  />
                </Row>

                <Row title="自定义保护名称" description="额外的 basename 或扩展名 deny glob（回车或点添加）" stack>
                  <TagInput
                    value={settings.customProtectedNames}
                    onChange={(v) => update("customProtectedNames", v)}
                    label="自定义保护名称"
                    placeholder="如：*.cache"
                    className="w-full"
                  />
                </Row>

                <Row title="自定义保护扩展名" description="额外的文件扩展名 deny glob（回车或点添加，不含点）" stack>
                  <TagInput
                    value={settings.customProtectedExts}
                    onChange={(v) => update("customProtectedExts", v)}
                    label="自定义保护扩展名"
                    placeholder="如：cache"
                    className="w-full"
                  />
                </Row>

                <Row title="路径白名单" description="命中的目录及其子目录在所有清理入口都不可删除，内置硬红线仍然生效" stack>
                  <TagInput
                    value={settings.customProtectedPaths}
                    onChange={(v) => update("customProtectedPaths", v)}
                    label="路径白名单"
                    placeholder="如：~/Projects/keep"
                    className="w-full"
                  />
                </Row>

                <Row title="可清理路径白名单" description="命中的路径及其子目录可绕过用户目录红线与受保护文件名/扩展名；系统、云盘、凭证红线仍然生效" stack>
                  <TagInput
                    value={settings.allowCleanupPaths}
                    onChange={(v) => update("allowCleanupPaths", v)}
                    label="可清理路径白名单"
                    placeholder="如：~/Library/Caches/JetBrains"
                    className="w-full"
                  />
                </Row>
              </Card>
            </>
          )}

          {section === "cleaning" && (
            <>
              <h1 className="mb-5 text-lg font-semibold">清理</h1>
              <Card title="默认行为">
                <Row title="默认删除方式" description="永久删除不可恢复，建议默认用废纸篓（§3.3）">
                  <Select
                    label="默认删除方式"
                    value={settings.defaultMethod}
                    onChange={set("defaultMethod")}
                    options={[
                      { value: "trash", label: "移到废纸篓" },
                      { value: "permanent", label: "永久删除" },
                    ]}
                  />
                </Row>
                <Row
                  title="保留最近使用项"
                  description="最近 N 天内使用过的缓存不会被推荐清理"
                >
                  <NumberField
                    label="保留天数"
                    value={settings.keepRecentDays}
                    onChange={set("keepRecentDays")}
                    unit="天"
                    min={0}
                    max={365}
                  />
                </Row>
                <Row
                  title="扫描历史记录数"
                  description="每次扫描都记录到清理历史页底部，0 = 不记录"
                >
                  <NumberField
                    label="扫描历史记录数"
                    value={settings.scanHistoryCount}
                    onChange={set("scanHistoryCount")}
                    unit="条"
                    min={0}
                    max={50}
                  />
                </Row>
                <Row
                  title="扫描趋势差分"
                  description="默认开；只读持久化每次扫描的大小，在概览展示 7/30 天增长榜，不自动删除"
                >
                  <Switch
                    checked={settings.scanTrendEnabled}
                    onChange={set("scanTrendEnabled")}
                    label="扫描趋势差分"
                  />
                </Row>
              </Card>
              <Card title="自动清理">
                <Row title="启用定时清理" description="按计划自动清理可再生缓存项，不会触碰会话数据">
                  <Switch
                    checked={settings.autoClean}
                    onChange={set("autoClean")}
                    label="启用定时清理"
                  />
                </Row>
                {settings.autoClean && (
                  <Row title="清理频率">
                    <Select
                      label="清理频率"
                      value={settings.autoCleanSchedule}
                      onChange={set("autoCleanSchedule")}
                      options={[
                        { value: "daily", label: "每天" },
                        { value: "weekly", label: "每周" },
                        { value: "monthly", label: "每月" },
                      ]}
                    />
                  </Row>
                )}
              </Card>
            </>
          )}

          {/* ── 性能 ────────────────────────────────────────────────────────── */}
          {section === "performance" && (
            <>
              <h1 className="mb-5 text-lg font-semibold">性能</h1>

              <Card title="性能门禁" description="默认关闭。开启后，系统资源不足时会拒绝扫描或清理，保护系统稳定性。关闭时扫描与清理不受资源限制拦截。">
                <Row title="启用性能门禁" description="当剩余磁盘空间、CPU 负载或内存不足时拒绝扫描与清理">
                  <Switch
                    checked={settings.perfGate}
                    onChange={set("perfGate")}
                    label="启用性能门禁"
                  />
                </Row>
                {settings.perfGate && (
                  <>
                    <Row title="扫描最低剩余(GB)" description="扫描前剩余磁盘小于此值则拒扫，默认 5 GB">
                      <NumberField
                        label="扫描最低剩余(GB)"
                        value={settings.gateMinFreeGBScan}
                        onChange={set("gateMinFreeGBScan")}
                        min={1}
                        max={100}
                        unit="GB"
                      />
                    </Row>
                    <Row title="清理最低剩余(GB)" description="清理前剩余磁盘小于此值则拒清，默认 2 GB">
                      <NumberField
                        label="清理最低剩余(GB)"
                        value={settings.gateMinFreeGBClean}
                        onChange={set("gateMinFreeGBClean")}
                        min={1}
                        max={100}
                        unit="GB"
                      />
                    </Row>
                    <Row title="CPU 负载阈值" description="系统负载高于此值则拒扫，默认 4.0">
                      <NumberField
                        label="CPU 负载阈值"
                        value={settings.gateMaxLoad}
                        onChange={set("gateMaxLoad")}
                        min={0.1}
                        max={32}
                        step={0.1}
                      />
                    </Row>
                    <Row title="最低可用内存(GB)" description="可用内存低于此值则拒扫，默认 1.0 GB">
                      <NumberField
                        label="最低可用内存(GB)"
                        value={settings.gateMinMemGB}
                        onChange={set("gateMinMemGB")}
                        min={0.1}
                        max={64}
                        step={0.1}
                        unit="GB"
                      />
                    </Row>
                    <Row title="检查批次大小" description="扫描时分批检查的文件数，默认 50">
                      <NumberField
                        label="检查批次大小"
                        value={settings.gateBatchSize}
                        onChange={set("gateBatchSize")}
                        min={10}
                        max={500}
                        unit="项"
                      />
                    </Row>
                    <Row title="检查间隔(ms)" description="性能检查间隔，默认 1000ms">
                      <NumberField
                        label="检查间隔(ms)"
                        value={settings.gateCheckIntervalMs}
                        onChange={set("gateCheckIntervalMs")}
                        min={100}
                        max={60000}
                        unit="ms"
                      />
                    </Row>
                  </>
                )}
              </Card>
            </>
          )}

          {/* ── AI 工具 ─────────────────────────────────────────────────────── */}
          {section === "ai" && (
            <>
              <h1 className="mb-5 text-lg font-semibold">AI 工具</h1>

              {/* AI 解释配置卡片：对齐 CachePal AI 设置——Base URL / 模型 /
                  API Key 显隐 / 高级设置折叠（推理模式、温度与 MaxTokens 可空
                  stepper、自定义请求头）。仅发送条目元数据，绝不上传文件内容。 */}
              <Card title="AI 解释" description="用 AI 了解条目用途与操作影响">
                <Row title="启用 AI 解释" description="使用 LLM 生成四要素解释（what/purpose/risk/keepImpact），仅供展示不作决策">
                  <Switch
                    checked={settings.aiExplain}
                    onChange={setAI("aiExplain")}
                    label="启用 AI 解释"
                  />
                </Row>

                {settings.aiExplain && (
                  <>
                    <Row title="提供商" description="选择 AI 服务提供商">
                      <Select
                        label="提供商"
                        value={settings.aiProvider}
                        onChange={setAI("aiProvider")}
                        options={[
                          { value: "ollama", label: "Ollama (本地)" },
                          { value: "openai-compatible", label: "OpenAI 兼容端点" },
                        ]}
                      />
                    </Row>

                    <Row title="Base URL" description="OpenAI 兼容服务地址，Ollama 保持默认即可">
                      <TextField
                        label="Base URL"
                        value={settings.aiEndpoint}
                        onChange={setAI("aiEndpoint")}
                        placeholder="https://api.example.com/v1"
                      />
                    </Row>
                    {aiEndpointProblem(settings.aiEndpoint) !== "" && (
                      <p className="px-4 pb-3 text-xs leading-relaxed text-destructive" role="status">
                        {t("此地址不会被使用")}：{t(aiEndpointProblem(settings.aiEndpoint))}
                      </p>
                    )}

                    <Row title="模型名称" description="例如：qwen2.5:7b, deepseek/deepseek-v4-flash">
                      <TextField
                        label="模型名称"
                        value={settings.aiModel}
                        onChange={setAI("aiModel")}
                      />
                    </Row>

                    <Row title="API Key" description="仅使用 OpenAI 兼容端点时需要；只保存在本机设置中">
                      <div className="relative">
                        <TextField
                          label="API Key"
                          type={showAIKey ? "text" : "password"}
                          value={settings.aiApiKey}
                          onChange={setAI("aiApiKey")}
                          placeholder="输入 API Key"
                          className="w-56 pr-9"
                        />
                        <button
                          type="button"
                          aria-label={showAIKey ? "隐藏 API Key" : "显示 API Key"}
                          onClick={() => setShowAIKey((v) => !v)}
                          className="focus-ring interactive absolute right-1.5 top-1/2 z-10 flex h-7 w-7 -translate-y-1/2 items-center justify-center rounded-md text-text-muted hover:text-text"
                        >
                          {showAIKey ? <EyeOff size={14} aria-hidden="true" /> : <Eye size={14} aria-hidden="true" />}
                        </button>
                      </div>
                    </Row>

                    <Row
                      title="保存设置"
                      description={aiSave.state === "fail" ? aiSave.msg : "修改会自动保存；也可手动保存并查看结果"}
                    >
                      <div className="flex items-center gap-2">
                        {aiSave.state === "saving" && (
                          <span className="text-xs text-text-muted">{t("保存中…")}</span>
                        )}
                        {aiSave.state === "ok" && (
                          <span className="text-xs text-[var(--regenerable)]">{t("已保存")}</span>
                        )}
                        {aiSave.state === "fail" && (
                          <span className="max-w-56 truncate text-xs text-destructive" role="status" title={aiSave.msg}>
                            {aiSave.msg || t("保存失败")}
                          </span>
                        )}
                        <Button variant="ghost" onClick={saveAI} disabled={aiSave.state === "saving"}>
                          {t("保存")}
                        </Button>
                      </div>
                    </Row>

                    <Row
                      title="连接测试"
                      description={
                        aiTest.state === "fail" && aiTest.msg ? aiTest.msg : "向配置的服务发送一次极短请求，验证可用性"
                      }
                    >
                      <div className="flex items-center gap-2">
                        {aiTest.state === "ok" && (
                          <span className="text-xs text-[var(--regenerable)]">连接成功</span>
                        )}
                        {aiTest.state === "testing" && <span className="text-xs text-text-muted">测试中…</span>}
                        <Button
                          variant="ghost"
                          onClick={() => {
                            setAITest({ state: "testing", msg: "" });
                            void AiExplainService.TestAIConnection().then((err) =>
                              setAITest(err ? { state: "fail", msg: err } : { state: "ok", msg: "" })
                            );
                          }}
                          disabled={aiTest.state === "testing"}
                        >
                          测试连接
                        </Button>
                      </div>
                    </Row>

                    <Row title="高级设置" description="推理模式、采样参数与自定义请求头">
                      <button
                        type="button"
                        aria-expanded={aiAdvanced}
                        onClick={() => setAIAdvanced((v) => !v)}
                        className="focus-ring interactive flex items-center gap-1 text-sm text-text-secondary hover:text-text"
                      >
                        <ChevronDown
                          size={14}
                          aria-hidden="true"
                          className={`transition-transform duration-150 ${aiAdvanced ? "rotate-180" : ""}`}
                        />
                        {aiAdvanced ? "收起" : "展开"}
                      </button>
                    </Row>

                    {aiAdvanced && (
                      <>
                        <Row title="推理模式" description="关闭推理时向兼容服务商发送 thinking/enable_thinking=false">
                          <Select
                            label="推理模式"
                            value={settings.aiReasoning}
                            onChange={setAI("aiReasoning")}
                            options={[
                              { value: "default", label: "服务商默认" },
                              { value: "disabled", label: "关闭推理" },
                            ]}
                          />
                        </Row>

                        <Row title="温度" description="0-2；点击数值恢复服务商默认">
                          <AiStepper
                            label="温度"
                            value={settings.aiTemperature}
                            onChange={setAI("aiTemperature")}
                            step={0.1}
                            min={0}
                            max={2}
                            fallback={0.2}
                          />
                        </Row>

                        <Row title="Max Tokens" description="单次响应上限；点击数值恢复服务商默认">
                          <AiStepper
                            label="Max Tokens"
                            value={settings.aiMaxTokens}
                            onChange={setAI("aiMaxTokens")}
                            step={128}
                            min={1}
                            max={4096}
                            fallback={512}
                          />
                        </Row>

                        <Row title="超时时间" description="毫秒为单位，默认 600000（10 分钟）；最小生效 10 分钟">
                          <NumberField
                            label="超时时间"
                            value={settings.aiTimeoutMs}
                            onChange={setAI("aiTimeoutMs")}
                            min={600000}
                            max={1800000}
                            unit="ms"
                          />
                        </Row>

                        <Row title="批次大小" description="每次扫描批量解释的条目上限，默认 20">
                          <NumberField
                            label="批次大小"
                            value={settings.aiBatchSize}
                            onChange={setAI("aiBatchSize")}
                            min={1}
                            max={100}
                            unit="项"
                          />
                        </Row>

                        <Row title="自定义请求头" description="值支持 {uuid} 与 {timestamp} 占位符，每次请求展开一次">
                          <div className="flex flex-col items-end gap-2">
                            {settings.aiCustomHeaders.length === 0 && (
                              <span className="text-xs text-text-muted">无</span>
                            )}
                            {settings.aiCustomHeaders.map((h, i) => (
                              <div key={i} className="flex items-center gap-1.5">
                                <input
                                  aria-label={`请求头 ${i + 1} 名称`}
                                  value={h.name}
                                  placeholder="X-Header"
                                  onChange={(e) =>
                                    setAI("aiCustomHeaders")(
                                      settings.aiCustomHeaders.map((x, j) =>
                                        j === i ? { ...x, name: e.target.value } : x
                                      )
                                    )
                                  }
                                  className="focus-ring h-[var(--control-h-sm)] w-28 rounded-lg border border-border bg-surface px-2 text-xs text-text shadow-sm placeholder:text-text-muted"
                                />
                                <input
                                  aria-label={`请求头 ${i + 1} 值`}
                                  value={h.value}
                                  placeholder="值或 {uuid}"
                                  onChange={(e) =>
                                    setAI("aiCustomHeaders")(
                                      settings.aiCustomHeaders.map((x, j) =>
                                        j === i ? { ...x, value: e.target.value } : x
                                      )
                                    )
                                  }
                                  className="focus-ring h-[var(--control-h-sm)] w-40 rounded-lg border border-border bg-surface px-2 text-xs text-text shadow-sm placeholder:text-text-muted"
                                />
                                <button
                                  type="button"
                                  aria-label={`删除请求头 ${h.name || i + 1}`}
                                  onClick={() =>
                                    setAI("aiCustomHeaders")(settings.aiCustomHeaders.filter((_, j) => j !== i))
                                  }
                                  className="focus-ring interactive flex h-7 w-7 items-center justify-center rounded-md text-text-muted hover:text-text"
                                >
                                  <X size={14} aria-hidden="true" />
                                </button>
                              </div>
                            ))}
                            <button
                              type="button"
                              onClick={() =>
                                setAI("aiCustomHeaders")([...settings.aiCustomHeaders, { name: "", value: "" }])
                              }
                              className="focus-ring interactive text-sm text-accent hover:underline"
                            >
                              添加请求头
                            </button>
                          </div>
                        </Row>
                      </>
                    )}
                  </>
                )}
              </Card>

              <Card title="模型价格" description="用于把本地 token 用量折算成估算花费，单位：美元 / 百万 token">
                <Row
                  title="单价表"
                  description={`已配置 ${settings.modelPrices?.length ?? 0} 个模型；未配置的模型只统计 token，不计入金额`}
                >
                  <Button variant="ghost" size="sm" onClick={() => setModelPriceOpen(true)}>
                    编辑价格
                  </Button>
                </Row>
                <Row title="30 天预算" description="按本地用量估算的预算上限，只在「AI 用量」页展示进度；0 表示不设预算">
                  <NumberField
                    label="30 天预算"
                    value={settings.modelBudgetUSD}
                    onChange={set("modelBudgetUSD")}
                    min={0}
                    max={100000}
                    unit="USD"
                  />
                </Row>
                <ModelPriceModal
                  open={modelPriceOpen}
                  onClose={() => setModelPriceOpen(false)}
                  prices={settings.modelPrices ?? []}
                  observedModels={[]}
                  onSave={(next) => {
                    update("modelPrices", next);
                    showToast(t("模型价格已保存"), "success");
                  }}
                />
              </Card>

              <Card title="会话归档删除">
                <Row
                  title="启用会话归档"
                  description="超出保留期的会话先 gzip 归档到冷目录，原件删除仍走回收站；归档目录不会被任何规则扫描。默认开"
                >
                  <Switch
                    checked={settings.sessionArchiveEnabled}
                    onChange={set("sessionArchiveEnabled")}
                    label="启用会话归档"
                  />
                </Row>
                {settings.sessionArchiveEnabled && (
                  <>
                    <Row title="最大保留天数" description="会话创建超过该天数才可能归档；Codex 默认 14 天，其他 30 天">
                      <NumberField
                        label="最大保留天数"
                        value={settings.sessionArchiveMaxAgeDays}
                        onChange={set("sessionArchiveMaxAgeDays")}
                        unit="天"
                        min={7}
                        max={365}
                      />
                    </Row>
                    <Row title="不活跃天数" description="会话最后活动超过该天数才归档，与保留天数同时满足">
                      <NumberField
                        label="不活跃天数"
                        value={settings.sessionArchiveMaxInactivityDays}
                        onChange={set("sessionArchiveMaxInactivityDays")}
                        unit="天"
                        min={1}
                        max={365}
                      />
                    </Row>
                    <Row title="每工具保留会话数" description="超出数量时归档最旧的会话">
                      <NumberField
                        label="每工具保留会话数"
                        value={settings.sessionArchiveMaxSessionsPerAgent}
                        onChange={set("sessionArchiveMaxSessionsPerAgent")}
                        unit="个"
                        min={1}
                        max={200}
                      />
                    </Row>
                  </>
                )}
              </Card>
              <Card title="旧文件归档">
                <Row
                  title="启用旧文件归档"
                  description="扫描桌面/文档/下载中长期未修改的文件，压缩到受保护的冷目录。只生成副本，不删除原文件；归档目录不会被任何规则扫描。默认开"
                >
                  <Switch
                    checked={settings.fileArchiveEnabled}
                    onChange={set("fileArchiveEnabled")}
                    label="启用旧文件归档"
                  />
                </Row>
                {settings.fileArchiveEnabled && (
                  <Row title="未修改天数" description="超过该天数未修改的普通文件才会出现在归档预览中">
                    <NumberField
                      label="未修改天数"
                      value={settings.fileArchiveMinAgeDays}
                      onChange={set("fileArchiveMinAgeDays")}
                      unit="天"
                      min={30}
                      max={730}
                    />
                  </Row>
                )}
              </Card>
              <SessionSyncCard />
              <Card title="相似媒体">
                <Row title="启用相似媒体检测" description="检测并分组相似的图片和视频文件，默认开">
                  <Switch
                    checked={settings.similarPhotosEnabled}
                    onChange={set("similarPhotosEnabled")}
                    label="启用相似媒体检测"
                  />
                </Row>
                {settings.similarPhotosEnabled && (
                  <>
                    <Row title="相似度阈值" description="0-1 之间，数值越高匹配越严格；默认 0.92">
                      <NumberField
                        label="相似度阈值"
                        value={settings.photoSimilarity}
                        onChange={set("photoSimilarity")}
                        min={0.1}
                        max={1}
                        step={0.01}
                      />
                    </Row>
                    <Row title="扫描上限" description="最多扫描文件数，默认 5000">
                      <NumberField
                        label="扫描上限"
                        value={settings.photoScanLimit}
                        onChange={set("photoScanLimit")}
                        min={100}
                        max={50000}
                        unit="个"
                      />
                    </Row>
                  </>
                )}
              </Card>

              <Card title="应用残留扫描">
                <Row
                  title="启用应用残留扫描"
                  description="检测卸载后遗留的支持文件、缓存和偏好设置，默认开"
                >
                  <Switch
                    checked={settings.appResidueEnabled}
                    onChange={set("appResidueEnabled")}
                    label="启用应用残留扫描"
                  />
                </Row>
              </Card>

              <Card title="技能管理">
                <Row title="启用技能管理" description="在侧栏「技能」页列出各 AI 工具技能目录中的技能，支持移除（进回收站）">
                  <Switch
                    checked={settings.skillsManagement}
                    onChange={set("skillsManagement")}
                    label="启用技能管理"
                  />
                </Row>
                {settings.skillsManagement && (
                  <>
                    <Row
                      title="自动检查更新"
                      description="打开技能页时自动在后台检查技能更新，默认开"
                    >
                      <Switch
                        checked={settings.skillsAutoCheckUpdates !== false}
                        onChange={set("skillsAutoCheckUpdates")}
                        label="自动检查更新"
                      />
                    </Row>
                    <Row
                      title="久未使用窗口"
                      description="技能清单按调用证据判断「久未使用」的最短天数；窗口过短容易误判"
                    >
                      <NumberField
                        label="久未使用窗口"
                        value={settings.skillIdleWindowDays}
                        onChange={set("skillIdleWindowDays")}
                        unit="天"
                        min={7}
                        max={365}
                      />
                    </Row>
                    <div className="border-t border-border px-5 py-3.5">
                      <div className="text-sm">扫描目录</div>
                      <div className="mt-0.5 text-xs text-text-secondary">
                        以下目录的直接子项会被识别为技能（~ 表示用户主目录）
                      </div>
                      <ul className="mt-2 space-y-1">
                        {(settings.skillDirs ?? []).map((d) => (
                          <li key={d}>
                            <code className="rounded bg-surface-2 px-2 py-1 font-mono text-2xs text-text-secondary">
                              {d}
                            </code>
                          </li>
                        ))}
                      </ul>
                    </div>
                  </>
                )}
              </Card>
            </>
          )}

          {/* ── AI 接入 ─────────────────────────────────────────────────────── */}
          {section === "mcp" && (
            <>
              <div className="mb-5">
                <h1 className="text-lg font-semibold">AI 接入</h1>
                <p className="mt-1 text-xs leading-relaxed text-text-muted">
                  让 Claude Code / Codex / Cursor 查询缓存并生成清理计划。删除仍走 CachePal
                  的回收站与风险闸门，且必须显式确认。
                </p>
              </div>

              <section className="mb-5">
                <h2 className="mb-2 px-1 text-sm font-medium text-text-secondary">从零开始</h2>
                <div className="card rounded-xl p-4 text-xs leading-relaxed text-text-secondary">
                  <ol className="space-y-2">
                    <li>
                      <span className="font-medium text-text">1. 确认 CachePal 正在运行。</span>
                      GUI 主程序本身就是 MCP server，退出应用后 agent 将无法连接；无需额外安装 CLI。
                    </li>
                    <li>
                      <span className="font-medium text-text">2. 把下方配置写入你的 agent。</span>
                      Claude Code 用 <code className="font-mono text-accent">claude mcp add-json</code>，
                      Cursor 写 MCP 配置文件，Codex 追加到 <code className="font-mono text-accent">~/.codex/config.toml</code>。
                      「复制 JSON / 复制 TOML」已填好本机可执行文件路径。
                    </li>
                    <li>
                      <span className="font-medium text-text">3. 重启 agent，在对话里直接提需求。</span>
                      例如「扫描缓存，找出能安全清理的大项」；agent 会自行调用工具。可用示例见下方「示例提问」。
                    </li>
                  </ol>
                </div>
              </section>

              <section className="mb-5">
                <h2 className="mb-2 px-1 text-sm font-medium text-text-secondary">服务信息</h2>
                <div className="card divide-y divide-border overflow-hidden rounded-xl">
                  <div className="px-4 py-3.5">
                    <div className="flex items-center justify-between gap-3">
                      <span className="text-md">可执行文件</span>
                      <span className="shrink-0 rounded-sm bg-surface-2 px-1.5 py-0.5 text-2xs text-text-muted">
                        MCP Server
                      </span>
                    </div>
                    <p className="mt-0.5 text-xs text-text-muted">
                      GUI 主程序本身即为 MCP server，无需额外安装 CLI。
                    </p>
                    <div className="mt-2 flex items-start gap-2 rounded-lg border border-border bg-surface-2 p-2">
                      <code className="min-w-0 flex-1 break-all font-mono text-2xs leading-relaxed text-text-secondary">
                        {mcpSetup?.command ?? "读取中…"}
                      </code>
                      <Button
                        variant="ghost"
                        size="sm"
                        icon={copied === "command" ? Check : Copy}
                        className="shrink-0"
                        disabled={!mcpSetup}
                        aria-label="复制可执行文件路径"
                        onClick={() => mcpSetup && copyMcp("command", mcpSetup.command)}
                      >
                        {copied === "command" ? "已复制" : "复制"}
                      </Button>
                    </div>
                  </div>
                  <div className="px-4 py-3.5">
                    <div className="flex items-center justify-between gap-3">
                      <span className="text-md">可用工具</span>
                      <span className="tabular shrink-0 rounded-lg bg-accent-soft px-2.5 py-1 text-sm text-accent">
                        {mcpSetup?.toolCount ?? "—"}
                      </span>
                    </div>
                    <div className="mt-2 flex flex-wrap gap-1">
                      {MCP_TOOLS.map(({ name }) => (
                        <code
                          key={name}
                          className="rounded-sm bg-surface-2 px-1.5 py-0.5 font-mono text-2xs text-text-muted"
                        >
                          {name}
                        </code>
                      ))}
                    </div>
                    <dl className="mt-3 space-y-1.5 border-t border-border pt-3">
                      {MCP_TOOLS.map(({ name, usage }) => (
                        <div key={name} className="flex gap-2 text-2xs leading-relaxed">
                          <dt className="w-20 shrink-0 font-mono text-accent">{name}</dt>
                          <dd className="min-w-0 text-text-muted">{usage}</dd>
                        </div>
                      ))}
                    </dl>
                  </div>
                </div>
              </section>

              <section className="mb-5">
                <h2 className="mb-2 px-1 text-sm font-medium text-text-secondary">删除授权</h2>
                <div className="card divide-y divide-border overflow-hidden rounded-xl">
                  <div className="px-4 py-3.5">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <span className="text-md">允许 agent 删除</span>
                          <span
                            className={`shrink-0 rounded-sm px-1.5 py-0.5 text-2xs ${
                              mcpSetup?.deleteEnabled ? "bg-accent-soft text-accent" : "bg-surface-2 text-text-muted"
                            }`}
                          >
                            {mcpSetup?.deleteEnabled ? "已授权" : "未授权"}
                          </span>
                        </div>
                        <p className="mt-0.5 text-xs leading-relaxed text-text-muted">
                          {mcpSetup?.deleteStatus ?? "读取中…"}
                        </p>
                      </div>
                      <label className="flex shrink-0 items-center gap-2 text-xs text-text-secondary">
                        <input
                          type="checkbox"
                          className="size-4 accent-[var(--accent)]"
                          checked={!!mcpSetup?.deleteEnabled}
                          disabled={!mcpSetup || mcpGrantBusy}
                          onChange={(e) => {
                            if (e.target.checked) {
                              setMcpGrantOpen(true);
                            } else {
                              setMcpDelete(false);
                            }
                          }}
                        />
                        授权
                      </label>
                    </div>
                    <p className="mt-2 text-2xs leading-relaxed text-text-muted">
                      授权绑定到「下方复制的客户端配置」：配置里带有一次性的会话 nonce，其他方式启动的
                      MCP server 不会继承这份授权。授权有效期 24 小时，到期自动失效。缓存类项目清理后仍在
                      系统废纸篓中，可撤销；敏感数据与本地模型只能由你在这里确认。
                    </p>
                  </div>
                </div>
              </section>

              <section className="mb-5">
                <h2 className="mb-2 px-1 text-sm font-medium text-text-secondary">客户端配置</h2>
                <div className="space-y-3">
                  <div className="rounded-xl border border-border bg-surface p-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <div className="min-w-0 flex-1">
                        <div className="text-md">Claude Code / Cursor</div>
                        <div className="mt-0.5 break-words text-xs text-text-muted">
                          Claude 可用 <code>claude mcp add-json</code>；Cursor 写入 MCP 配置文件
                        </div>
                      </div>
                      <Button
                        variant="secondary"
                        size="sm"
                        className="shrink-0"
                        disabled={!mcpSetup}
                        onClick={() => mcpSetup && copyMcp("claude", mcpSetup.claudeJson)}
                      >
                        {copied === "claude" ? "已复制" : "复制 JSON"}
                      </Button>
                    </div>
                    <pre className="mt-2.5 max-h-32 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-surface-2 p-2.5 font-mono text-2xs leading-relaxed text-text-secondary">
                      {mcpSetup?.claudeJson ?? "读取中…"}
                    </pre>
                  </div>
                  <div className="rounded-xl border border-border bg-surface p-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <div className="min-w-0 flex-1">
                        <div className="text-md">Codex</div>
                        <div className="mt-0.5 break-words text-xs text-text-muted">
                          追加到 <code>~/.codex/config.toml</code>
                        </div>
                      </div>
                      <Button
                        variant="secondary"
                        size="sm"
                        className="shrink-0"
                        disabled={!mcpSetup}
                        onClick={() => mcpSetup && copyMcp("codex", mcpSetup.codexToml)}
                      >
                        {copied === "codex" ? "已复制" : "复制 TOML"}
                      </Button>
                    </div>
                    <pre className="mt-2.5 max-h-32 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-surface-2 p-2.5 font-mono text-2xs leading-relaxed text-text-secondary">
                      {mcpSetup?.codexToml ?? "读取中…"}
                    </pre>
                  </div>
                </div>
              </section>

              <section className="mb-5">
                <h2 className="mb-2 px-1 text-sm font-medium text-text-secondary">示例提问</h2>
                <p className="mb-2 px-1 text-xs text-text-muted">复制后发给 agent，或照着描述自己的需求。</p>
                <div className="card divide-y divide-border overflow-hidden rounded-xl">
                  {MCP_PROMPT_EXAMPLES.map((prompt, i) => (
                    <div key={prompt} className="flex items-start gap-3 px-4 py-3">
                      <p className="min-w-0 flex-1 text-xs leading-relaxed text-text-secondary">{prompt}</p>
                      <Button
                        variant="ghost"
                        size="sm"
                        icon={copied === `prompt-${i}` ? Check : Copy}
                        className="shrink-0"
                        aria-label={`复制示例提问 ${i + 1}`}
                        onClick={() => copyMcp(`prompt-${i}`, prompt)}
                      >
                        {copied === `prompt-${i}` ? "已复制" : "复制"}
                      </Button>
                    </div>
                  ))}
                </div>
              </section>

              <section className="mb-5">
                <h2 className="mb-2 px-1 text-sm font-medium text-text-secondary">Agent 的使用顺序</h2>
                <div className="card rounded-xl p-4 text-xs leading-relaxed text-text-secondary">
                  <ol className="space-y-2">
                    <li>
                      <span className="font-medium text-accent">1. scan</span> — 看能清什么。只读，不改文件。
                    </li>
                    <li>
                      <span className="font-medium text-accent">2. explain</span> — 拿不准某项时，问清它是什么、删了会怎样、能否重建。
                    </li>
                    <li>
                      <span className="font-medium text-accent">3. plan</span> — 让 agent 按目标空间生成有序计划并签发 planToken；只读。
                    </li>
                    <li>
                      <span className="font-medium text-accent">4. clean</span> — 只有这一步会删除，且必须显式确认；非安全项要带 planToken，删除走废纸篓可撤销。
                    </li>
                  </ol>
                  <p className="mt-3 rounded-lg bg-surface-2 p-2.5 text-2xs text-text-muted">
                    辅助工具：<code className="font-mono">rules</code> 看规则清单与健康度、
                    <code className="font-mono">projects</code> 按项目查构建缓存与 git 状态、
                    <code className="font-mono">attribution</code> 做磁盘空间归因、
                    <code className="font-mono">history</code> 查扫描与可撤销的清理记录。均可直接使用，无需按上面的顺序。
                  </p>
                  <p className="mt-2 rounded-lg bg-surface-2 p-2.5 text-2xs text-text-muted">
                    计划签发 15 分钟后失效，磁盘状态变化也会被拒绝。
                    这些约束已写进 MCP 的 initialize 指令，客户端会自动收到。
                  </p>
                </div>
              </section>

              {mcpError && <div className="mb-4 text-xs text-destructive">{mcpError}</div>}
              {mcpSetup?.note && (
                <p className="text-2xs leading-relaxed text-text-muted">{mcpSetup.note}</p>
              )}
            </>
          )}
          {section === "notifications" && (
            <>
              <h1 className="mb-5 text-lg font-semibold">通知</h1>
              <Card title="系统通知">
                <Row title="清理完成后通知" description="后台清理结束或任务失败时弹出系统通知">
                  <Switch
                    checked={settings.notifyOnComplete}
                    onChange={set("notifyOnComplete")}
                    label="清理完成后通知"
                  />
                </Row>
                <Row title="低磁盘提醒阈值" description="可用空间低于该值时提醒扫描">
                  <NumberField
                    label="低磁盘阈值"
                    value={settings.lowDiskThresholdGb}
                    onChange={set("lowDiskThresholdGb")}
                    unit="GB"
                    min={1}
                    max={500}
                  />
                </Row>
              </Card>
            </>
          )}

          {/* ── 高级 ────────────────────────────────────────────────────────── */}
          {section === "sysmaint" && (
            <>
              <h1 className="mb-5 text-lg font-semibold">系统维护</h1>
              <div className="mb-4 rounded-lg border border-border bg-surface-2 px-4 py-3 text-xs text-text-secondary">
                这些功能不参与主清理流程，删除一律进回收站；引导类操作只提供官方命令，不会代为执行。全部默认开启。
              </div>
              <Card title="菜单栏仪表盘">
                <Row title="托盘显示磁盘余量" description="托盘菜单每秒展示磁盘可用空间与占用条，仅文案变化时刷新，空闲零开销">
                  <Switch
                    checked={settings.sysmaintMetrics}
                    onChange={set("sysmaintMetrics")}
                    label="托盘显示磁盘余量"
                  />
                </Row>
              </Card>
              <Card title="进程与启动项">
                <Row title="进程管理" description="列出正在运行的进程，可结束当前用户的进程；结束 AI agent 进程前会额外确认">
                  <Switch
                    checked={settings.sysmaintProcess}
                    onChange={set("sysmaintProcess")}
                    label="启用进程管理"
                  />
                </Row>
                <Row title="开机启动项" description="列出用户级开机启动项，可禁用/启用（macOS）；Windows 为只读查看">
                  <Switch
                    checked={settings.sysmaintStartup}
                    onChange={set("sysmaintStartup")}
                    label="启用启动项管理"
                  />
                </Row>
              </Card>
              <Card title="应用与系统">
                <Row title="应用卸载" description="应用本体 + 12 类残留一并列清单，勾选后进回收站；系统应用不可卸载">
                  <Switch
                    checked={settings.sysmaintUninstall}
                    onChange={set("sysmaintUninstall")}
                    label="启用应用卸载"
                  />
                </Row>
                <Row title="注册表清理（Windows）" description="只扫文件关联残留，铁证条件全部满足才列出；删除前自动导出 .reg 备份">
                  <Switch
                    checked={settings.sysmaintRegistry}
                    onChange={set("sysmaintRegistry")}
                    label="启用注册表清理"
                  />
                </Row>
                <Row title="右键菜单清理（Windows）" description="扫描注册表中指向已卸载软件的失效右键菜单项；三态判定，删除前自动导出 .reg 备份">
                  <Switch
                    checked={settings.sysmaintContextMenu}
                    onChange={set("sysmaintContextMenu")}
                    label="启用右键菜单清理"
                  />
                </Row>
                <Row title="系统瘦身（Windows）" description="测量休眠文件与 WinSxS 占用，只提供官方命令（powercfg / DISM），不代为执行">
                  <Switch
                    checked={settings.sysmaintSlim}
                    onChange={set("sysmaintSlim")}
                    label="启用系统瘦身"
                  />
                </Row>
              </Card>
              <Card title="软件信息库">
                <Row
                  title="数据来源"
                  description={
                    catalogInfo
                      ? `当前使用${catalogInfo.source === "remote" ? "从仓库更新" : "随安装包自带"}的数据：${catalogInfo.casks.toLocaleString()} 条 macOS 软件记录、${catalogInfo.winget.toLocaleString()} 条 Windows 软件记录、${catalogInfo.zapPaths.toLocaleString()} 条已知残留路径。简介已译为中文，无需联网即可使用。`
                      : "正在读取软件信息库状态…"
                  }
                >
                  <div className="flex items-center gap-2">
                    <Button
                      variant="secondary"
                      icon={catalogBusy ? Loader2 : CloudDownload}
                      spinning={catalogBusy}
                      disabled={catalogBusy}
                      onClick={() => void runCatalogUpdate()}
                    >
                      {catalogBusy ? "更新中…" : "检查更新"}
                    </Button>
                    {catalogInfo?.source === "remote" && (
                      <Button
                        variant="ghost"
                        disabled={catalogBusy}
                        onClick={() => void runCatalogReset()}
                      >
                        恢复内置
                      </Button>
                    )}
                  </div>
                </Row>
                <Row
                  title="数据包地址"
                  description="留空表示使用本仓库（GitHub HanoCode/CachePal）的数据目录。更新内容必须通过 SHA-256 校验，缺少校验值会被拒绝"
                >
                  <TextField
                    value={settings.appCatalogURL}
                    onChange={(v) => update("appCatalogURL", v)}
                    label="数据包地址"
                    placeholder="https://raw.githubusercontent.com/HanoCode/CachePal/main/internal/core/appcatalog/data/"
                    className="w-72"
                  />
                </Row>
                {catalogInfo && catalogInfo.sources.length > 0 && (
                  <div className="border-t border-border/60 py-3 text-2xs text-text-muted">
                    数据来源与许可：
                    {catalogInfo.sources.map((s, i) => (
                      <span key={s.id}>
                        {i > 0 ? "、" : ""}
                        <a href={s.url} target="_blank" rel="noreferrer" className="underline">
                          {s.name}
                        </a>
                        （{s.license}）
                      </span>
                    ))}
                  </div>
                )}
              </Card>
              <Card title="文件清理">
                <Row title="大文件清理" description="扫描所选目录中 ≥50MB 的文件，勾选后移入回收站；阈值可随时重过滤，不重扫">
                  <Switch
                    checked={settings.largeFilesEnabled}
                    onChange={set("largeFilesEnabled")}
                    label="启用大文件清理"
                  />
                </Row>
                <Row title="重复文件清理" description="按内容两段哈希找完全相同的副本，每组至少保留一份；APFS 克隆与硬链接按真实可释放量提示">
                  <Switch
                    checked={settings.duplicateFilesEnabled}
                    onChange={set("duplicateFilesEnabled")}
                    label="启用重复文件清理"
                  />
                </Row>
                <Row title="安装包清理" description="扫描下载目录等位置中的安装包；Windows 只列 14 天以上且校验过的 MSI，勾选后移入回收站，可撤销">
                  <Switch
                    checked={settings.installerEnabled}
                    onChange={set("installerEnabled")}
                    label="启用安装包清理"
                  />
                </Row>
                <Row title="磁盘空间分析" description="du 语义只读扫描任意文件夹：treemap 空间分布 + 快照对比空间变化；条目可入回收站，可撤销">
                  <Switch
                    checked={settings.sysmaintDisk}
                    onChange={set("sysmaintDisk")}
                    label="启用磁盘空间分析"
                  />
                </Row>
              </Card>
            </>
          )}
          {section === "advanced" && (
            <>
              <h1 className="mb-5 text-lg font-semibold">高级</h1>
              <Card title="应用卸载残留">
                <Row
                  title="启用残留扫描"
                  description="默认关；只列出卸载后遗留的目录，按风险分档，全部默认不勾，Group Containers 等仅审核"
                >
                  <Switch
                    checked={settings.appResidueEnabled}
                    onChange={set("appResidueEnabled")}
                    label="启用残留扫描"
                  />
                </Row>
              </Card>
              <Card title="确认与安全">
                <Row
                  title="清理确认策略"
                  description="控制点击清理前是否弹出清单确认（§3.3）"
                >
                  <Select
                    label="确认策略"
                    value={settings.confirmPolicy}
                    onChange={set("confirmPolicy")}
                    options={[
                      { value: "always", label: "每次都确认" },
                      { value: "non-regenerable", label: "仅不可再生项确认" },
                      { value: "never", label: "不再询问" },
                    ]}
                  />
                </Row>
              </Card>
              <Card title="远程规则商店">
                <Row
                  title="规则清单地址"
                  description="留空使用官方源；填 off 关闭远程商店；填自建源必须是 HTTPS（本机回环地址除外）"
                >
                  <TextField
                    value={settings.ruleStoreURL}
                    onChange={(v) => update("ruleStoreURL", v)}
                    label="规则清单地址"
                    placeholder="https://example.com/rules/registry.json"
                    className="w-72"
                  />
                </Row>
              </Card>
              <Card title="规则编辑">
                <Row
                  title="允许修改内置规则"
                  description="默认关；开启后可在规则商店编辑内置规则，修改以同 ID 覆盖文件保存，关闭即恢复内置原样"
                >
                  <Switch
                    checked={settings.allowBuiltinRuleEdit}
                    onChange={(v) => {
                      if (v) setRuleEditConfirm(true);
                      else update("allowBuiltinRuleEdit", false);
                    }}
                    label="允许修改内置规则"
                  />
                </Row>
              </Card>
              <Card title="配置迁移">
                <Row title="导出清理配置" description="导出扫描范围、分类、默认删除方式与忽略规则；不包含 API Key 和本机外观偏好">
                  <Button
                    variant="secondary"
                    size="sm"
                    icon={CloudUpload}
                    onClick={() => {
                      void exportCleanupSettings().then((msg) => showToast(msg ? msg : "已导出清理配置", msg ? "error" : "success"));
                    }}
                  >
                    导出
                  </Button>
                </Row>
                <Row title="导入清理配置" description="先读取文件并预览摘要，确认后才会应用到本机设置">
                  <Button
                    variant="secondary"
                    size="sm"
                    icon={CloudDownload}
                    onClick={() => {
                      void previewCleanupSettingsImport().then((preview) => {
                        if (!preview.ok) {
                          if (preview.message !== "cancelled") showToast(preview.message ?? "导入失败", "error");
                          return;
                        }
                        setTransferPreview(preview);
                      });
                    }}
                  >
                    导入
                  </Button>
                </Row>
              </Card>
              <Card title="扫描范围">
                <Row
                  title="扫描的缓存分类"
                  description="未勾选的分类不参与扫描，至少保留一个"
                >
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => update("scanCategories", [...DEFAULT_SCAN_CATEGORIES])}
                  >
                    恢复默认分类
                  </Button>
                </Row>
                {SCAN_CATEGORY_OPTIONS.map((key) => (
                  <Row key={key} title={categoryLabel(key)} description={t(CATEGORY_HELP_KEY[key])}>
                    <Switch
                      checked={selectedCategories.includes(key)}
                      onChange={(v) => toggleCategory(key, v)}
                      label={`${categoryLabel(key)}扫描分类`}
                    />
                  </Row>
                ))}
                <Row
                  title="扫描系统级缓存"
                  description="需先勾选「系统」分类，再开启此开关扫描需管理员权限的目录"
                >
                  <Switch
                    checked={settings.scanSystemCaches}
                    onChange={set("scanSystemCaches")}
                    label="扫描系统级缓存"
                  />
                </Row>
              </Card>
            </>
          )}
          </HighlightContext.Provider>
        </div>
      </div>

      <Modal
        open={!!transferPreview}
        onClose={() => setTransferPreview(null)}
        label={t("确认导入清理配置？")}
        width={460}
        initialFocusSelector="[data-action='cancel']"
      >
        <h2 className="text-base font-semibold">{t("确认导入清理配置？")}</h2>
        <p className="mt-2 text-xs leading-relaxed text-text-secondary">
          {t("将覆盖扫描范围、分类、默认删除方式与忽略规则；其余设置保持不变。")}
        </p>
        <div className="mt-3 rounded-lg bg-surface-2 px-3 py-2 text-2xs text-text-secondary">
          <div>{t("删除方式")}：{transferPreview?.method === "permanent" ? t("永久删除") : t("移到回收站")}</div>
          <div>{t("扫描根目录")}：{transferPreview?.scanRoots?.length ?? 0}</div>
          <div>{t("忽略规则")}：{transferPreview?.ignoredRuleIds?.length ?? 0}</div>
          <div>{t("系统维护开关")}：{transferPreview?.sysmaintEnabled ? t("开") : t("关")}</div>
        </div>
        <div className="mt-5 flex justify-end gap-2">
          <Button data-action="cancel" onClick={() => setTransferPreview(null)}>
            {t("取消")}
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              if (!transferPreview) return;
              void applyCleanupSettingsImport(transferPreview).then((msg) => {
                setTransferPreview(null);
                if (msg) showToast(msg, "error");
                else {
                  showToast(t("已导入清理配置"), "success");
                  void load();
                }
              });
            }}
          >
            {t("确认导入")}
          </Button>
        </div>
      </Modal>

      <Modal
        open={mcpGrantOpen}
        onClose={() => setMcpGrantOpen(false)}
        label={t("授权 MCP 删除")}
        width={520}
        initialFocusSelector="[data-action='cancel']"
      >
        <div className="mb-4 flex items-start gap-3">
          <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-destructive-soft text-destructive">
            <AlertTriangle size={18} aria-hidden="true" />
          </span>
          <div className="min-w-0">
            <h2 className="text-base font-semibold">{t("允许 AI agent 自主清理缓存？")}</h2>
            <p className="mt-2 text-xs leading-relaxed text-text-secondary">
              {t("开启后，连接本机的 agent 可以在无需你逐项确认的情况下，按计划把缓存移入废纸篓。删除仍受风险闸门、受保护路径与项目引用检查约束，且可在废纸篓或历史页撤销；但 agent 可能被网页、文件或对话内容诱导向你未预期的项目发起清理。不使用 agent 时请保持关闭。")}
            </p>
          </div>
        </div>
        <ul className="mb-4 space-y-1.5 rounded-lg border border-border bg-surface-2 p-3 text-xs leading-relaxed text-text-secondary">
          <li>• {t("仅缓存类规则可被清理；会话历史、模型权重、系统级位置一律需要你在这里确认。")}</li>
          <li>• {t("授权 24 小时后自动失效，可随时关闭。")}</li>
          <li>• {t("授权后需重新复制客户端配置并重启 agent 才会生效。")}</li>
        </ul>
        <div className="flex justify-end gap-2">
          <Button data-action="cancel" onClick={() => setMcpGrantOpen(false)}>
            {t("取消")}
          </Button>
          <Button variant="primary" disabled={mcpGrantBusy} onClick={() => setMcpDelete(true)}>
            {t("确认授权")}
          </Button>
        </div>
      </Modal>

      <Modal
        open={userDirAuthOpen}
        onClose={() => setUserDirAuthOpen(false)}
        label={t("授权用户目录清理")}
        width={520}
        initialFocusSelector="[data-action='cancel']"
      >
        <div className="mb-4 flex items-start gap-3">
          <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-destructive-soft text-destructive">
            <AlertTriangle size={18} aria-hidden="true" />
          </span>
          <div className="min-w-0">
            <h2 className="text-base font-semibold">{t("授权清理个人目录？")}</h2>
            <p className="mt-2 text-xs leading-relaxed text-text-secondary">
              {t("开启后，Desktop / Documents / Downloads 等个人目录将纳入扫描与清理范围。这些目录不是缓存，请确认其中没有仍需保留的文件；删除仍经回收站，可撤销。")}
            </p>
          </div>
        </div>
        {fdaStatus?.isMacOS && !fdaStatus.granted && (
          <div className="mb-4 rounded-lg border border-border bg-surface-2 p-3">
            <p className="text-xs leading-relaxed text-text-secondary">
              {t("部分受保护的应用数据还需要 macOS 完全磁盘访问权限才能读取。可先前往系统设置授权，再回来确认开启。")}
            </p>
            <Button className="mt-2" onClick={() => void openPrivacySettings()}>
              {t("前往系统设置")}
            </Button>
          </div>
        )}
        <div className="flex justify-end gap-2">
          <Button data-action="cancel" onClick={() => setUserDirAuthOpen(false)}>
            {t("取消")}
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              update("allowUserDirsCleanup", true);
              setUserDirAuthOpen(false);
            }}
          >
            {t("确认授权")}
          </Button>
        </div>
      </Modal>

      <Modal
        open={ruleEditConfirm}
        onClose={() => setRuleEditConfirm(false)}
        label={t("确认开启内置规则修改")}
        width={460}
        initialFocusSelector="[data-action='cancel']"
      >
        <div className="mb-4 flex items-start gap-3">
          <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-destructive-soft text-destructive">
            <AlertTriangle size={18} aria-hidden="true" />
          </span>
          <div>
            <h2 className="text-base font-semibold">{t("确认开启内置规则修改？")}</h2>
            <p className="mt-2 text-xs leading-relaxed text-text-secondary">
              {t("内置规则会影响扫描范围与清理建议。开启后，编辑结果会写入自定义规则目录并覆盖同 ID 内置规则；关闭开关即可恢复内置原样。")}
            </p>
          </div>
        </div>
        <div className="flex justify-end gap-2">
          <Button data-action="cancel" onClick={() => setRuleEditConfirm(false)}>
            {t("取消")}
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              update("allowBuiltinRuleEdit", true);
              setRuleEditConfirm(false);
            }}
          >
            {t("确认开启")}
          </Button>
        </div>
      </Modal>
    </div>
  );
}

/**
 * 可空的数值步进器：null 显示「服务商默认」（CachePal 同语义——请求体不携带
 * 该字段），此时按 +/- 设为 fallback 起点；点击数值恢复服务商默认。
 */
function AiStepper({
  value,
  onChange,
  label,
  step,
  min,
  max,
  fallback,
}: {
  value: number | null;
  onChange: (v: number | null) => void;
  label: string;
  step: number;
  min: number;
  max: number;
  fallback: number;
}) {
  const clamp = (n: number) => Math.min(max, Math.max(min, +n.toFixed(2)));
  const btn =
    "focus-ring interactive flex h-full w-9 items-center justify-center text-text-secondary hover:text-text";
  return (
    <div className="flex h-[var(--control-h)] items-center rounded-lg border border-border bg-surface shadow-sm">
      <button
        type="button"
        aria-label={`${label} 减少`}
        onClick={() => onChange(value === null ? fallback : clamp(value - step))}
        className={btn}
      >
        <Minus size={14} aria-hidden="true" />
      </button>
      <button
        type="button"
        aria-label={value === null ? `${label} 设为服务商默认` : `${label} 恢复服务商默认`}
        onClick={() => onChange(value === null ? fallback : null)}
        className="focus-ring interactive h-full min-w-0 flex-1 px-2 text-sm"
      >
        {value === null ? (
          <span className="text-text-secondary">服务商默认</span>
        ) : (
          <span className="tabular text-text">{value}</span>
        )}
      </button>
      <button
        type="button"
        aria-label={`${label} 增加`}
        onClick={() => onChange(value === null ? fallback : clamp(value + step))}
        className={btn}
      >
        <Plus size={14} aria-hidden="true" />
      </button>
    </div>
  );
}
