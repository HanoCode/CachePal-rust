/**
 * Domain types shared by the service layer, stores and views.
 *
 * These mirror the DTOs the Go TaskService will emit (DESIGN.md §8). Sizes are
 * computed on the backend and shipped pre-formatted + raw, so the frontend only
 * displays them (§1 — never re-stats in JS).
 */

/** Regenerability axis — the ONLY source of delete risk (§2.1). */
export type Regenerability = "regenerable" | "redownload" | "destructive";

/** Data-type axis — neutral, carries NO risk color (§2.2). */
export type ItemKind = "cache" | "session" | "model" | "log";

/** Scan lifecycle, mirrored from the backend task state machine (§6). */
export type ScanState =
  | "idle"
  | "scanning"
  | "preview"
  | "cleaning"
  | "done";

export interface DiskInfo {
  /** e.g. "Macintosh HD" */
  label: string;
  totalBytes: number;
  freeBytes: number;
  reclaimableBytes: number;
}

/** 概览页磁盘下拉的一项；system 标记由平台层给出，始终可用。 */
export interface OverviewDisk {
  name: string;
  mountPoint: string;
  totalBytes: number;
  availableBytes: number;
  usedBytes: number;
  system: boolean;
}

export interface OverviewSnapshot {
  device: {
    cpuPercent: number;
    memoryPercent: number;
    gpuPercent?: number;
    cpuTemperatureC?: number;
    networkUploadBps: number;
    networkDownloadBps: number;
    diskReadBps: number;
    diskWriteBps: number;
    cpuAvailable: boolean;
    memoryAvailable: boolean;
    gpuAvailable: boolean;
    temperatureAvailable: boolean;
    networkAvailable: boolean;
    diskIOAvailable: boolean;
  };
  hardware: {
    deviceName: string;
    cpuName: string;
    coreCount: number;
    threadCount: number;
    memoryBytes: number;
    gpuName: string;
    osName: string;
    osVersion: string;
    arch: string;
  };
  cleanup: {
    reclaimableBytes: number;
    scannedAt: string;
    sourceCount: number;
    itemCount: number;
  };
  disk: DiskInfo;
  disks: OverviewDisk[];
  updatedAt: string;
}

/** A leaf cache item at a concrete path — the checkbox unit. */
/** 四要素说明：是什么 / 用途 / 风险 / 不删影响。仅供展示，不参与任何清理决策。 */
export interface Explanation {
  what: string;
  purpose: string;
  risk: string;
  keepImpact: string;
  source: "rule" | "ai";
  /** AI 解释状态：ok/rule_fallback/not_configured/timeout/quota/connection/invalid_response/empty_response/cancelled/unknown */
  aiStatus?: string;
  /** AI 解释错误信息（简短、安全可展示） */
  aiError?: string;
}

export interface CacheItem {
  id: string;
  /** Absolute path, shown in tooltip / detail panel. */
  path: string;
  /** All concrete paths measured for this item (may span multiple globs). */
  paths?: string[];
  displayName: string;
  bytes: number;
  fileCount: number;
  lastUsedDaysAgo: number | null;
  kind: ItemKind;
  regenerability: Regenerability;
  /** Human explanation of what deleting does — the trust builder (§5.2). */
  deleteEffect: string;
  /** Stronger warning shown before clean confirmation when present. */
  impactWarning?: string;
  /** The raw core 7-level risk label, shown in the detail panel. */
  risk?: string;
  /** Whether the user may toggle this item at all (core enforces). */
  selectable?: boolean;
  /** Core's derived default checkbox state (Risk.DefaultSelected). */
  defaultChecked?: boolean;
  /** 系统项的官方命令（argv 数组）；可复制，也可在二次确认后经后端提权执行。 */
  guide?: string[];
  /** 四要素说明（展示用，不影响风险/勾选）。 */
  explanation?: Explanation;
  /** AI 解释状态：ok/rule_fallback/not_configured/timeout/quota/connection/invalid_response/empty_response/cancelled/unknown */
  aiStatus?: string;
  /** AI 解释错误信息（简短、安全可展示） */
  aiError?: string;
  /** 24h 内有修改：默认不勾选，但仍可选。 */
  needsReview?: boolean;
  /** 结构化影响元数据（design-baseline §2.2）；全部可选，缺省回退 deleteEffect。 */
  rebuildCost?: string;
  rebuildCostNote?: string;
  requiresNetwork?: boolean;
  shared?: boolean;
  affectsLoginState?: boolean;
  postCleanHint?: string;
  /** 系统级禁删位置：只测量 + guide，禁止按路径删除。 */
  noPathDelete?: boolean;
}

/** 汇总页分组的归属大类，由规则的 category 字段决定（见 internal/core/rule/rules）。 */
export type SourceCategory =
  | "agent"
  | "devenv"
  | "devtool"
  | "browser"
  | "system"
  | "social"
  | "office"
  | "game"
  | "diagnostic"
  | "other";

/** 扫描分类全集与默认勾选集合；与后端 SettingsService 保持一致。 */
export const ALL_SCAN_CATEGORIES: SourceCategory[] = [
  "agent",
  "devtool",
  "devenv",
  "browser",
  "system",
  "social",
  "office",
  "game",
  "diagnostic",
  "other",
];
export const DEFAULT_SCAN_CATEGORIES: SourceCategory[] = ["agent", "devtool"];

/** A source row aggregates its child items. */
export interface CacheSource {
  id: string;
  name: string;
  icon: string; // lucide icon key; mapped in the view
  category: SourceCategory;
  /** 品牌标识（如 claude、codex、vscode），用于取 logo；无品牌时为空字符串。 */
  vendor: string;
  items: CacheItem[];
  /** Highest regenerability across items (drives the row badge). */
  worstRegenerability: Regenerability;
}

/** Per-agent breakdown for the Agents view (§5.2) — columns derived on backend. */
export interface AgentStats {
  id: string;
  name: string;
  icon: string;
  /** Byte totals per data class; null means "no data of this kind". */
  sessionBytes: number | null;
  cacheBytes: number | null;
  modelBytes: number | null;
  lastActiveDaysAgo: number;
  /** Highest regenerability across all the agent's items. */
  worstRegenerability: Regenerability;
}

/* ── 技能管理（SkillsService）：清单 + 问题标记 + 安全移除 ─────────────────── */

/** 技能问题标记，语义与后端 core/skills 对齐。 */
export type SkillIssue =
  | "broken_link" // 软链目标不存在
  | "no_meta" // 缺 SKILL.md
  | "duplicate" // 同名内容一致的实体副本
  | "diverged"; // 同名副本内容分叉

/** 一个技能条目（实体目录或软链）。 */
export interface SkillInfo {
  dir: string;
  name: string;
  dirName: string;
  description?: string;
  path: string;
  link: boolean;
  linkTarget?: string;
  linkValid: boolean;
  sizeBytes: number;
  fileCount: number;
  lastFileActivityDaysAgo: number;
  hash?: string;
  issues: SkillIssue[];
  modified?: string;
  installedAt?: string;
}

/** 技能清单扫描结果。 */
export interface SkillsList {
  dirs: string[];
  skills: SkillInfo[];
  totalBytes: number;
  scannedAt: string;
}

/** 逐项移除结果。 */
export interface SkillTrashItem {
  path: string;
  name: string;
  status: "deleted" | "skipped" | "failed";
  note?: string;
}

/** 一次移除运行的结果。 */
export interface SkillTrashResult {
  taskID: string;
  deletedCount: number;
  skippedCount: number;
  failedCount: number;
  reclaimed: number;
  undoable: boolean;
  items: SkillTrashItem[];
}

/* ── 技能管理进阶：来源 / 更新 / 版本历史 / 技能目录 ─────────────────────────── */

/** 技能文件夹的来源。 */
export interface SkillOrigin {
  kind: string; // cachepal, skills-cli, git
  repo: string; // GitHub owner/name
  ref: string; // 分支/标签；空 = 默认分支
  path: string; // 仓库内目录；空 = 仓库根
  remote?: string; // git 远端 URL
  tree?: string; // 安装时的 git tree 哈希
}

/** 一个技能文件夹的更新状态。 */
export interface SkillUpdate {
  path: string;
  name: string;
  origin: SkillOrigin;
  local: string;
  remote: string;
  status: "unknown" | "current" | "update" | "missing" | "error";
  modified: boolean;
  error?: string;
  checkedAt: number;
}

/** 一条可恢复的技能版本快照。 */
export interface SkillVersion {
  id: string;
  path: string;
  name: string;
  action: string; // upgrade, rollback, restore
  at: number; // 毫秒时间戳
  exists: boolean; // 原始路径当前是否存在
}

/** 技能根目录（可安装目标）。 */
export interface SkillInstallTarget {
  name: string;
  path: string;
}

/** 仓库里一个可安装的技能目录。 */
export interface SkillCatalogEntry {
  name: string;
  origin: SkillOrigin;
  installed: string[];
  sameName: string[];
}

/** skills.sh 的搜索结果。 */
export interface SkillDiscoveryEntry {
  name: string;
  slug: string;
  repo: string;
  installs: number;
  installed: string[];
  sameName: string[];
}

/** 一个目标目录的安装结果。 */
export interface SkillCatalogInstallResult {
  dir: string;
  path: string;
  error?: string;
}

/** 升级请求与结果。 */
export interface SkillUpgradeRequest {
  path: string;
  force: boolean;
}
export interface SkillUpgradeResult {
  path: string;
  tree?: string;
  error?: string;
}

/* ── AI 工具（AIAgentsService）────────────────────────────────────────────── */

/** AI 工具的一个可清理条目（后端已量好大小，前端不 stat）。 */
export interface AiAgentItem {
  agentKey: string;
  targetID: string;
  name: string;
  desc: string;
  /** rule.Risk 七级语义字符串：safe / regret / sensitive / confirm / … */
  risk: string;
  path: string;
  paths: string[];
  sizeBytes: number;
  fileCount: number;
  /** agent 图标标识，用于前端渲染 agent logo。 */
  icon?: string;
}

/** 一个模型的 token 单价（USD / 百万 token），由用户在模型设置中维护。 */
export interface ModelPrice {
  model: string;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
}

/** 一个模型的本地用量与估算花费。 */
export interface AiUsageModel {
  model: string;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  totalTokens: number;
  priced: boolean;
  cost: number;
}

/** 一个 AI 工具的用量汇总。 */
export interface AiUsageAgent {
  key: string;
  name: string;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  totalTokens: number;
  estimatedCost: number;
  unpricedTokens: number;
  models: AiUsageModel[];
}

/** 「用量与花费」页结果。金额只是按本地单价折算的估算，不等于账单。 */
export interface AiUsage {
  scannedAt: string;
  currency: string;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  totalTokens: number;
  estimatedCost: number;
  unpricedTokens: number;
  unpricedModels: string[];
  observedModels: string[];
  agents: AiUsageAgent[];
  models: AiUsageModel[];
  /** 设置里的 30 天预算上限（USD）；0 表示未设置。 */
  budgetUSD: number;
  periodDays: number;
  note: string;
}

/** 已安装的 AI 软件。 */
export interface AiAssetTool {
  key: string;
  name: string;
  desc: string;
  icon?: string;
  logo?: string;
  homePath: string;
  totalBytes: number;
  targetCount: number;
}

/** 本地模型。 */
export interface AiAssetModel {
  runtime: string;
  name: string;
  path: string;
  sizeBytes: number;
  fileCount: number;
  modified?: string;
}

/** 「已安装 AI 软件与模型」页结果。 */
export interface AiAssets {
  scannedAt: string;
  tools: AiAssetTool[];
  models: AiAssetModel[];
  modelBytes: number;
  note: string;
}

/** 一个 AI agent 的扫描结果。 */
export interface AiAgentScan {
  key: string;
  name: string;
  desc: string;
  /** 图标标识，用于前端渲染 agent logo。 */
  icon?: string;
  /** aiidelist 目录图标资产 key，本地优先兜底使用。 */
  logo?: string;
  installed: boolean;
  homePath: string;
  items: AiAgentItem[];
  totalBytes: number;
  scannedAt: string;
}

/** 全部 agent 的清单。 */
export interface AiAgentsList {
  agents: AiAgentScan[];
  scannedAt: string;
  totalBytes: number;
  /** 后端扫描阶段：agents（仅安装状态）或 details（含缓存明细）。 */
  stage?: string;
}

export interface McpServerDeclaration {
  name: string;
  command?: string | null;
  args: string[];
  envKeys: string[];
}

export interface McpDeclarations {
  source: string;
  configPath: string;
  available: boolean;
  servers: McpServerDeclaration[];
  error?: string | null;
}

/** 逐项清理结果。 */
export interface AiTrashItem {
  path: string;
  name: string;
  status: "deleted" | "skipped" | "failed";
  note?: string;
}

export interface AiTrashResult {
  taskID: string;
  deletedCount: number;
  skippedCount: number;
  failedCount: number;
  reclaimed: number;
  undoable: boolean;
  items: AiTrashItem[];
}



/** 一次清理的 df 对账：预估来自候选体积，实际来自卷可用空间变化。 */
export interface SpaceReconcile {
  estimatedBytes: number;
  actualBytes: number;
  note?: string;
}

/** 清理前快照的一条可还原条目（后端从撤销台账回填）。 */
export interface CleanSnapshotEntry {
  ruleId?: string;
  originalPath: string;
  trashedName?: string;
  sizeBytes: number;
  movedAt?: string;
}

/** One completed cleaning task, for the History view (§5.2). */
export interface CleanRecord {
  id: string;
  /** ISO timestamp. */
  startedAt: string;
  /** Source names touched, e.g. ["npm", "Go 构建缓存"]. */
  sources: string[];
  reclaimedBytes: number;
  deletedCount: number;
  skippedCount: number;
  failedCount: number;
  /** "trash" = recoverable via Trash; "permanent" = gone. */
  method: "trash" | "permanent";
  /** Per-item outcomes for the expandable detail. */
  results: { label: string; status: "deleted" | "skipped" | "failed"; note?: string }[];
  /** Whether this run can still be undone (files still in the OS trash). */
  undoable?: boolean;
  /** 预测释放 vs 实际可用空间变化；旧记录可能没有该字段。 */
  spaceReconcile?: SpaceReconcile;
  /** 本次实际移入回收站的条目；从持久化撤销台账读取。 */
  snapshot?: CleanSnapshotEntry[];
  snapshotCount?: number;
  /** 记录来源模块：clean=深度清理，其余为系统维护各模块。 */
  source?: "clean" | "uninstall" | "largefiles" | "duplicates" | "diskanalysis";
}

/** 扫描历史页的一条扫描记录：每次成功扫描都记录一条。 */
export interface ScanRecord {
  startedAt: string;
  /** 本次扫描耗时（毫秒）。 */
  durationMs: number;
  /** 扫描到的来源（规则）数。 */
  sourceCount: number;
  /** 扫描到的可清理项总数。 */
  itemCount: number;
  /** 本次扫描报告的可回收空间。 */
  reclaimableBytes: number;
}

/** One path the scanner could not measure, with a stable reason key. */
export interface ScanSkippedItem {
  path: string;
  reason: "permissionDenied" | "readErrors" | "excluded";
}

/**
 * Scan-side evidence for paths left out of the result (§6). Counts are FULL
 * totals; items is capped by the Go scanner, so truncated means the list is
 * incomplete while the counts remain exact.
 */
export interface ScanCoverage {
  skippedCount: number;
  permissionDenied: number;
  readErrors: number;
  excluded: number;
  truncated: boolean;
  items: ScanSkippedItem[];
}

/** Aggregated numbers shown on the dashboard. */
export interface ScanSummary {
  disk: DiskInfo;
  sources: CacheSource[];
  /** Reclaimable = sum of regenerable + redownload bytes (NOT sessions). */
  reclaimableBytes: number;
  scannedAt: string;
  /** 本次扫描被用户中断；其余字段无意义，UI 须保留上次结果。 */
  cancelled?: boolean;
  /** Recent cleaning records for the History view (§5.2). */
  history: CleanRecord[];
  /** Absent for old persisted results and scans with no exclusions. */
  coverage?: ScanCoverage;
}

/** How a completed clean disposes of files (§3.3). */
export type DeleteMethod = "trash" | "permanent";

/** Confirmation aggressiveness (§3.3). */
export type ConfirmPolicy = "always" | "non-regenerable" | "never";

/** User preferences persisted to the backend (Settings view, §5.2). */
export interface Settings {
  // General
  language: "zh-CN" | "en";
  theme: "light" | "dark" | "system";
  /** Close button behavior: minimize to tray vs quit. */
  closeAction: "tray" | "quit";
  /** Start at login, showing only the tray icon. */
  autoStart: boolean;

  // Cleaning
  defaultMethod: DeleteMethod;
  /** Auto-clean on a schedule. */
  autoClean: boolean;
  autoCleanSchedule: "daily" | "weekly" | "monthly" | "every3days";
  /** Skip items used within the last N days. */
  keepRecentDays: number;

  // Notifications
  notifyOnComplete: boolean;
  lowDiskThresholdGb: number;

  // Rules
  /** Where custom scan rules live. */
  customRulesDir: string;
  /** Allow same-ID custom rules or remote packs to override builtin rules. */
  allowBuiltinRuleEdit: boolean;
  /** Remote rule store catalog URL. Empty uses cached or builtin catalog. */
  ruleStoreURL: string;
  /** Whether to show the mouse halo scroll effect. */
  mouseHaloEnabled: boolean;

  // Advanced
  /** Confirm policy for regenerable items (§3.3). */
  confirmPolicy: ConfirmPolicy;
  /** Scan system-level caches (needs elevation). */
  scanSystemCaches: boolean;
  /** 启动后是否在后台自动扫描一次。 */
  autoScanOnLaunch: boolean;
  /** 参与扫描的缓存分类；空数组视为不限制。 */
  scanCategories: SourceCategory[];
  /** 扫描范围：盘符或目录列表；空数组表示全盘。 */
  scanRoots: string[];

  // Updates
  /** 每天自动检查一次更新。 */
  autoCheckUpdates: boolean;

  // ── 2026-12-01 集成裁决新增字段 ──────────────────────────────────────────────
  // Cleaning
  minItemMB: number;
  maxItemMB: number;
  ignoredRuleIds: string[];
  historyRetentionDays: number;
  /** 扫描历史保留条数：每次扫描都记录；0 = 不记录。 */
  scanHistoryCount: number;
  /** 扫描快照差分（默认关）：只读增长榜，不自动删。 */
  scanTrendEnabled: boolean;
  showUnknownItems: boolean;
  timeBuckets: number[];
  /** 按目标空间勾选；0 = 不启用。 */
  targetFreeGB: number;

  // AI tools（默认关，只支持不开启）
  agentDeepClean: boolean;
  agentRetentionDays: number;
  agentKeepArchived: boolean;
  /** 会话归档：默认开；原件删除仍走回收站管线。 */
  sessionArchiveEnabled: boolean;
  sessionArchiveMaxAgeDays: number;
  sessionArchiveMaxInactivityDays: number;
  sessionArchiveMaxSessionsPerAgent: number;
  sessionArchivePerAgent: Record<string, number>;
  /** 旧文件归档：默认开；只压缩到冷目录，不删除原文件。 */
  fileArchiveEnabled: boolean;
  fileArchiveMinAgeDays: number;
  skillsManagement: boolean;
  skillsAutoCheckUpdates: boolean;
  skillDirs: string[];
  skillIdleWindowDays: number;

  // Space accounting
  sizeAccounting: "reclaimable" | "logical";
  spaceReconcile: boolean;
  largeFilesEnabled: boolean;
  largeFileMinMB: number;
  largeFilesRoots: string[];
  // 重复文件清理（系统维护模块）：默认关；MinKB 单位 KB；keeperRule 供前端智能选择。
  duplicateFilesEnabled: boolean;
  duplicateFileMinKB: number;
  duplicateFilesRoots: string[];
  duplicateKeeperRule: "shortestPath" | "shortestName" | "oldestModified" | "newestModified";
  similarPhotosEnabled: boolean;
  photoSimilarity: number;
  photoScanLimit: number;
  appResidueEnabled: boolean;

  // 系统维护模块开关（docs/sysmaint-design.md）：全部默认关
  sysmaintMetrics: boolean;
  sysmaintProcess: boolean;
  sysmaintStartup: boolean;
  sysmaintUninstall: boolean;
  sysmaintRegistry: boolean;
  sysmaintContextMenu: boolean;
  sysmaintSlim: boolean;
  sysmaintDisk: boolean; // 磁盘空间分析（只读分析 + 回收站删除）
  installerEnabled: boolean; // 安装包清理（只读扫描 + 回收站删除）
  /** 软件信息库在线更新的清单地址；空字符串使用内置地址。 */
  appCatalogURL: string;

  // AI analysis（默认关；启用后 provider 默认 ollama，不是 rule）
  aiExplain: boolean;
  aiProvider: "ollama" | "openai-compatible" | "openai" | "anthropic" | "google" | "azure-openai" | "cohere" | "deepseek" | "qwen" | "localai" | "custom";
  aiEndpoint: string;
  aiModel: string;
  aiApiKey: string; // 用户提供的 API Key，仅发送到配置的 endpoint（字段名对齐绑定模型 aiApiKey）
  aiReasoning: "default" | "disabled"; // disabled 时发送 thinking/enable_thinking 关闭标志
  aiTemperature: number | null; // null = 服务商默认
  aiMaxTokens: number | null; // null = 服务商默认
  aiTimeoutMs: number;
  aiBatchSize: number;
  aiCustomHeaders: { name: string; value: string }[]; // {uuid}/{timestamp} 占位符可用
  /** 模型价目表（USD / 百万 token），仅用于本地 token 用量估算。 */
  modelPrices: ModelPrice[];
  /** 30 天用量预算上限（USD）；0 表示不设预算。 */
  modelBudgetUSD: number;
  
  // AI Analysis扩展功能
  /** AI分析功能开关 */
  aiAnalysisEnabled: boolean;
  /** 支持的分析类型 */
  aiAnalysisTypes: string[];
  /** 默认分析提供商 */
  aiDefaultProvider: string;
  /** 个性化学习开关 */
  aiPersonalization: boolean;
  /** 反馈收集开关 */
  aiFeedbackEnabled: boolean;
  /** 分析结果缓存时间（分钟） */
  aiCacheTTL: number;
  /** 性能优化：并发分析数量 */
  aiConcurrentAnalyses: number;
  /** 隐私设置：发送系统信息 */
  aiSendSystemInfo: boolean;
  /** 隐私设置：发送使用历史 */
  aiSendUsageHistory: boolean;

  // Safety
  refCheckEnabled: boolean;
  refCheckScope: "project" | "all";
  refCheckBudgetMs: number;
  productionGlobs: string[];
  backupLedgerPath: string;
  cloudSyncProtected: boolean;
  userDirsProtected: boolean;
  allowUserDirsCleanup: boolean;
  customProtectedNames: string[];
  customProtectedExts: string[];
  customProtectedPaths: string[];
  /** 显式放行的清理路径；豁免用户目录红线与受保护文件名/扩展名。 */
  allowCleanupPaths: string[];
  linuxTrashBackend: "auto" | "gio" | "trash-put";

  // Performance
  perfGate: boolean;
  gateMinFreeGBScan: number;
  gateMinFreeGBClean: number;
  gateMaxLoad: number;
  gateMinMemGB: number;
  gateBatchSize: number;
  gateCheckIntervalMs: number;

  // Auto clean（默认关，且只允许 RiskSafe）
  autoCleanTime: string;
  autoCleanRiskMax: "safe";
  autoCleanRequireIdle: boolean;

  // Policy budget（0 = 不限）
  policyMaxItems: number;
  policyMaxBytesMB: number;
  policyMaxSensitive: number;
}

// AI Analysis Types
export interface SystemAnalysisRequest {
  /** 分析类型：startup/slow, process/busy, cleanup/safe, storage/low, optimization/performance, privacy/security, apps/uninstall */
  analysisType: string;
  /** 用户描述的问题或上下文 */
  context: string;
}

export interface SystemSuggestion {
  title: string;
  description: string;
  /** 建议操作：navigate_to/run_scan/show_details/apply_optimization */
  action: string;
  /** 操作目标：页面路径或功能标识 */
  target: string;
  /** 置信度 0-100 */
  confidence: number;
}

export interface SystemMetrics {
  [key: string]: string | number;
}

export interface SystemAnalysisResult {
  requestId: string;
  /** AI分析文本 */
  analysis: string;
  /** 具体建议 */
  suggestions: SystemSuggestion[];
  /** 相关指标 */
  metrics: SystemMetrics;
}

export interface AiHeader {
  name: string;
  value: string;
}

// AI Analysis相关类型
export interface AIProviderInfo {
  id: string;
  name: string;
  description: string;
  supportedAnalysis: string[];
  requiresAPIKey: boolean;
  costPerToken?: number;
  maxConcurrent: number;
  defaultEndpoint: string;
  defaultModel: string;
}

export interface AnalysisTypeInfo {
  id: string;
  name: string;
  description: string;
  icon: string;
  enabled: boolean;
  defaultProvider?: string;
  requiresSystemInfo: boolean;
  privacyLevel: "low" | "medium" | "high";
}

export interface AIAnalysisRequest {
  type: string;
  targets: AnalysisTarget[];
  systemInfo?: SystemInfoDTO;
  preferences?: UserPreferencesDTO;
  provider?: string;
  priority: "realtime" | "background";
}

export interface AnalysisTarget {
  id: string;
  type: string;
  path?: string;
  name: string;
  size?: number;
  metrics?: Record<string, string>;
}

export interface AIAnalysisResponse {
  requestId: string;
  type: string;
  summary: string;
  insights: Insight[];
  actions: Action[];
  confidence: number;
  provider: string;
  cost?: CostEstimate;
  metadata?: Record<string, any>;
  timestamp: string;
}

export interface Insight {
  title: string;
  description: string;
  severity: "info" | "warning" | "error" | "critical";
  category: string;
  evidence?: Evidence[];
  confidence: number;
  tags?: string[];
}

export interface Evidence {
  source: string;
  value: string;
  confidence: number;
}

export interface Action {
  id: string;
  title: string;
  description: string;
  steps?: Step[];
  benefits?: Benefit[];
  risks?: Risk[];
  confidence: number;
  effort: "low" | "medium" | "high";
  priority: "immediate" | "soon" | "later";
  autoApply?: boolean;
}

export interface Step {
  order: number;
  description: string;
  command?: string;
  requires?: string[];
}

export interface Benefit {
  type: "storage" | "battery" | "performance" | "privacy" | "security";
  description: string;
  estimated?: string;
  confidence: number;
}

export interface Risk {
  type: "data-loss" | "stability" | "privacy" | "performance";
  description: string;
  severity: "low" | "medium" | "high" | "critical";
  probability: number;
  mitigation?: string;
}

export interface CostEstimate {
  inputTokens: number;
  outputTokens: number;
  costUSD: number;
  latencyMS: number;
}

export interface UserFeedback {
  analysisId: string;
  actionId?: string;
  helpfulness: number;
  comments?: string;
  applied?: boolean;
}

export interface PersonalizationProfile {
  userId: string;
  preferences: {
    language: string;
    riskTolerance: "conservative" | "balanced" | "aggressive";
    technicalLevel: "beginner" | "intermediate" | "expert";
    privacyLevel: "strict" | "balanced" | "permissive";
  };
  behavior: {
    cleaningFrequency: "daily" | "weekly" | "monthly" | "rarely";
    commonActions: string[];
    ignoredItems: string[];
    favoriteFeatures: string[];
  };
  riskProfile: {
    deletionMistakes: number;
    regretRate: number;
    recoveryUsage: number;
  };
  recommendations: PersonalizedRecommendation[];
}

export interface PersonalizedRecommendation {
  id: string;
  type: string;
  target: string;
  reason: string;
  confidence: number;
  priority: "high" | "medium" | "low";
  shownCount: number;
  accepted: boolean;
  acceptedAt?: string;
  effectiveness?: number;
}

// AI扩展功能类型定义（不修改现有Settings接口）
export interface AIExtendedConfig {
  /** AI分析功能开关 */
  aiAnalysisEnabled?: boolean;
  /** 支持的分析类型 */
  aiAnalysisTypes?: string[];
  /** 默认分析提供商 */
  aiDefaultProvider?: string;
  /** 个性化学习开关 */
  aiPersonalization?: boolean;
  /** 反馈收集开关 */
  aiFeedbackEnabled?: boolean;
  /** 分析结果缓存时间（分钟） */
  aiCacheTTL?: number;
  /** 性能优化：并发分析数量 */
  aiConcurrentAnalyses?: number;
  /** 隐私设置：发送系统信息 */
  aiSendSystemInfo?: boolean;
  /** 隐私设置：发送使用历史 */
  aiSendUsageHistory?: boolean;
}

export interface AIAnalysisRequestDTO {
  type: string;
  targets: AnalysisTargetDTO[];
  systemInfo?: SystemInfoDTO;
  preferences?: UserPreferencesDTO;
  provider?: string;
  priority: "realtime" | "background";
}

export interface AnalysisTargetDTO {
  id: string;
  type: string;
  path?: string;
  name: string;
  size?: number;
  metrics?: Record<string, string>;
}

export interface SystemInfoDTO {
  os: string;
  totalMemory: number;
  freeMemory: number;
  totalDisk: number;
  freeDisk: number;
  batteryLevel: number;
  cpuUsage: number;
  processCount: number;
}

export interface UserPreferencesDTO {
  language: string;
  riskTolerance: "conservative" | "balanced" | "aggressive";
  technicalLevel: "beginner" | "intermediate" | "expert";
  privacyLevel: "strict" | "balanced" | "permissive";
}
