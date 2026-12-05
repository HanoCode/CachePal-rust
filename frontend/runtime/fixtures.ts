/**
 * 基础框架阶段的只读演示数据。
 *
 * Rust 后端尚未移植的业务方法统一返回 NotImplemented；适配层用这里的
 * fixture 填屏，保证所有页面 UI 可点、可看。后续逐项实现 Rust 服务后，
 * 后端返回真实值即自动覆盖，无需改页面。
 */

const GB = 1024 ** 3;
const MB = 1024 ** 2;
const now = () => new Date().toISOString();

const disk = {
  label: "Macintosh HD",
  totalBytes: 994 * GB,
  freeBytes: 218 * GB,
  reclaimableBytes: 18.6 * GB,
};

const item = (
  id: string,
  name: string,
  sizeBytes: number,
  risk = "safe",
  regenerability = "regenerable",
  category = "cache",
) => ({
  id,
  name,
  risk,
  kind: category,
  regenerability,
  selectable: true,
  defaultChecked: risk === "safe",
  sizeBytes,
  itemCount: Math.max(1, Math.round(sizeBytes / (2 * MB))),
  lastUsedDaysAgo: 12,
  impact: "删除后会在下次使用时自动重建",
  paths: [`~/Library/Caches/${id}`],
  rebuildCost: "low",
  rebuildCostNote: "通常在数秒内重建",
  explanation: {
    what: `${name}是应用生成的临时数据。`,
    purpose: "用于加速启动和重复访问。",
    risk: "属于可再生数据。",
    keepImpact: "保留只会占用磁盘空间。",
    source: "rule",
  },
});

const sources = [
  {
    id: "codex",
    name: "Codex",
    icon: "bot",
    category: "agent",
    vendor: "codex",
    worstRegenerability: "regenerable",
    items: [
      item("codex-sessions", "会话记录", 1.8 * GB, "regret", "redownload", "session"),
      item("codex-cache", "缓存索引", 842 * MB, "safe", "regenerable"),
      item("codex-models", "模型权重", 4.2 * GB, "measure_only", "destructive", "model"),
    ],
  },
  {
    id: "claude",
    name: "Claude Code",
    icon: "bot",
    category: "agent",
    vendor: "claude",
    worstRegenerability: "redownload",
    items: [
      item("claude-sessions", "会话转录", 1.2 * GB, "regret", "redownload", "session"),
      item("claude-cache", "工具缓存", 624 * MB, "safe", "regenerable"),
    ],
  },
  {
    id: "vscode",
    name: "VS Code",
    icon: "code",
    category: "devtool",
    vendor: "vscode",
    worstRegenerability: "regenerable",
    items: [
      item("vscode-cache", "编辑器缓存", 1.1 * GB),
      item("vscode-logs", "扩展日志", 186 * MB),
    ],
  },
  {
    id: "chrome",
    name: "Chrome",
    icon: "globe",
    category: "browser",
    vendor: "chrome",
    worstRegenerability: "redownload",
    items: [
      item("chrome-cache", "浏览器缓存", 2.4 * GB),
      item("chrome-code-cache", "代码缓存", 712 * MB, "regret", "redownload"),
    ],
  },
  {
    id: "npm",
    name: "npm",
    icon: "package",
    category: "devenv",
    vendor: "npm",
    worstRegenerability: "regenerable",
    items: [item("npm-cache", "npm 缓存", 3.6 * GB)],
  },
  {
    id: "go",
    name: "Go",
    icon: "code",
    category: "devenv",
    vendor: "go",
    worstRegenerability: "regenerable",
    items: [item("go-build", "Go 构建缓存", 2.8 * GB)],
  },
];

function summary() {
  return {
    disk,
    sources,
    reclaimableBytes: sources.flatMap((s) => s.items)
      .filter((it) => it.regenerability !== "destructive")
      .reduce((sum, it) => sum + it.sizeBytes, 0),
    scannedAt: now(),
    coverage: { skippedCount: 3, permissionDenied: 0, readErrors: 1, excluded: 2, truncated: false, items: [] },
  };
}

export const settings: Record<string, unknown> = {
  language: "zh-CN",
  theme: "light",
  closeAction: "tray",
  autoStart: true,
  defaultMethod: "trash",
  autoClean: false,
  autoCleanSchedule: "weekly",
  keepRecentDays: 30,
  notifyOnComplete: true,
  lowDiskThresholdGb: 20,
  customRulesDir: "~/.cachepal/rules",
  allowBuiltinRuleEdit: false,
  ruleStoreURL: "",
  confirmPolicy: "non-regenerable",
  mouseHaloEnabled: false,
  scanSystemCaches: false,
  autoScanOnLaunch: false,
  scanCategories: ["agent", "devtool", "devenv", "browser"],
  scanRoots: [],
  autoCheckUpdates: true,
  minItemMB: 0,
  maxItemMB: 0,
  ignoredRuleIds: [],
  historyRetentionDays: 90,
  scanHistoryCount: 5,
  scanTrendEnabled: true,
  showUnknownItems: true,
  timeBuckets: [0, 1, 3, 7, 14, 30, 90, 180, 365],
  targetFreeGB: 0,
  agentDeepClean: false,
  agentRetentionDays: 30,
  agentKeepArchived: true,
  sessionArchiveEnabled: true,
  sessionArchiveMaxAgeDays: 30,
  sessionArchiveMaxInactivityDays: 7,
  sessionArchiveMaxSessionsPerAgent: 10,
  sessionArchivePerAgent: { codex: 14, claude: 30 },
  fileArchiveEnabled: true,
  fileArchiveMinAgeDays: 90,
  skillsManagement: true,
  skillsAutoCheckUpdates: true,
  skillDirs: ["~/.agents/skills", "~/.claude/skills", "~/.codex/skills", "~/.workbuddy/skills"],
  skillIdleWindowDays: 14,
  sizeAccounting: "reclaimable",
  spaceReconcile: true,
  largeFilesEnabled: true,
  largeFileMinMB: 100,
  largeFilesRoots: [],
  duplicateFilesEnabled: true,
  duplicateFileMinKB: 200,
  duplicateFilesRoots: [],
  duplicateKeeperRule: "shortestPath",
  similarPhotosEnabled: true,
  photoSimilarity: 0.92,
  photoScanLimit: 5000,
  appResidueEnabled: true,
  sysmaintMetrics: true,
  sysmaintProcess: true,
  sysmaintStartup: true,
  sysmaintUninstall: true,
  sysmaintRegistry: true,
  sysmaintContextMenu: true,
  sysmaintSlim: true,
  sysmaintDisk: true,
  installerEnabled: true,
  appCatalogURL: "",
  aiExplain: false,
  aiProvider: "ollama",
  aiEndpoint: "http://127.0.0.1:11434",
  aiModel: "",
  aiAPIKey: "",
  aiReasoning: "default",
  aiTemperature: null,
  aiMaxTokens: null,
  aiTimeoutMs: 600000,
  aiBatchSize: 20,
  aiCustomHeaders: [],
  modelPrices: [],
  modelBudgetUSD: 0,
  refCheckEnabled: true,
  refCheckScope: "project",
  refCheckBudgetMs: 2000,
  productionGlobs: [],
  backupLedgerPath: "~/.cachepal/backup-ledger.json",
  cloudSyncProtected: true,
  userDirsProtected: true,
  allowUserDirsCleanup: false,
  customProtectedNames: [],
  customProtectedExts: [],
  customProtectedPaths: [],
  allowCleanupPaths: [],
  linuxTrashBackend: "auto",
  perfGate: false,
  gateMinFreeGBScan: 5,
  gateMinFreeGBClean: 2,
  gateMaxLoad: 4.0,
  gateMinMemGB: 1.0,
  gateBatchSize: 50,
  gateCheckIntervalMs: 1000,
  autoCleanTime: "03:00",
  autoCleanRiskMax: "safe",
  autoCleanRequireIdle: true,
  policyMaxItems: 0,
  policyMaxBytesMB: 0,
  policyMaxSensitive: 0,
};

const sample = {
  memory: { total: 32 * GB, used: 18 * GB, app: 11 * GB, wired: 3 * GB, compressed: 1 * GB, cached: 4 * GB, pressure: 1, swapUsed: 0, swapTotal: 2 * GB },
  cpu: { usage: 24, load1: 2.1, load5: 1.8, load15: 1.6 },
  disk: { total: 994 * GB, used: 776 * GB, free: 218 * GB },
  battery: null,
  machine: { thermal: 1, chipTemp: 46, fanCount: 0, fans: [], power: 0, perfCpu: 24, effCpu: 12, gpu: 4, gpuMemory: 0, diskRead: 1_200_000, diskWrite: 640_000, diskTemp: 32, netDown: 240_000, netUp: 80_000, netKind: "wifi", displaySig: "builtin" },
  health: 92,
  updatedAt: now(),
};

const machineInfo = {
  model: "MacBook Pro",
  modelId: "Mac15,6",
  perfCores: 6,
  effCores: 4,
  gpuCores: 16,
  displays: [{ id: 1, name: "内置显示器", builtin: true, width: 3024, height: 1964, hz: 120 }],
  displaySig: "builtin",
  ssd: { model: "APPLE SSD AP0512R", capacity: 994 * GB, smart: true, warning: 0, tempC: 32, spare: 100, used: 4, written: 18 },
};

const agents = [
  { id: "codex", name: "Codex", icon: "codex", sessionBytes: 1.8 * GB, cacheBytes: 842 * MB, modelBytes: 4.2 * GB, lastActiveDaysAgo: 0, worstRegenerability: "destructive" },
  { id: "claude", name: "Claude Code", icon: "claude", sessionBytes: 1.2 * GB, cacheBytes: 624 * MB, modelBytes: null, lastActiveDaysAgo: 1, worstRegenerability: "redownload" },
  { id: "cursor", name: "Cursor", icon: "cursor", sessionBytes: 480 * MB, cacheBytes: 320 * MB, modelBytes: null, lastActiveDaysAgo: 3, worstRegenerability: "regenerable" },
];

const history = [
  { id: "task-demo-1", startedAt: now(), reclaimedBytes: 2.4 * GB, deletedCount: 6, skippedCount: 1, failedCount: 0, method: "trash", results: [], undoable: true, source: "clean" },
  { id: "task-demo-2", startedAt: new Date(Date.now() - 86400000).toISOString(), reclaimedBytes: 860 * MB, deletedCount: 3, skippedCount: 0, failedCount: 0, method: "trash", results: [], undoable: true, source: "largefiles" },
];

const cleanResult = {
  taskId: `task-${Date.now()}`,
  reclaimed: 1.2 * GB,
  method: "trash",
  undoable: true,
  deletedCount: 3,
  skippedCount: 0,
  failedCount: 0,
};

const processList = {
  denied: false,
  current: "bws",
  page: 1,
  pageSize: 25,
  total: 4,
  pages: 1,
  items: [
    { pid: 1024, ppid: 1, name: "Codex", command: "/Applications/Codex.app", cpu: 12.4, rssBytes: 840 * MB, startTime: "09:12", user: "bws", ports: [1420], appName: "Codex" },
    { pid: 2048, ppid: 1, name: "Google Chrome", command: "/Applications/Google Chrome.app", cpu: 8.2, rssBytes: 1.4 * GB, startTime: "09:20", user: "bws", ports: [] },
    { pid: 3072, ppid: 1, name: "VS Code", command: "/Applications/Visual Studio Code.app", cpu: 3.1, rssBytes: 620 * MB, startTime: "10:05", user: "bws", ports: [3000] },
    { pid: 4096, ppid: 1, name: "cachepal-rust", command: "target/debug/cachepal-rust", cpu: 1.4, rssBytes: 180 * MB, startTime: "10:30", user: "bws", ports: [] },
  ],
};

const startupList = {
  denied: false,
  items: [
    { label: "Dropbox", path: "/Applications/Dropbox.app", program: "Dropbox", runAtLoad: true, loaded: true, disabled: false, source: "user", canToggle: true, unknown: false, appleSystem: false, kind: "login item" },
    { label: "Spotify", path: "/Applications/Spotify.app", program: "Spotify", runAtLoad: true, loaded: false, disabled: true, source: "user", canToggle: true, unknown: false, appleSystem: false, kind: "login item" },
  ],
};

const apps = {
  denied: false,
  supported: true,
  platform: "darwin",
  apps: [
    { name: "Slack", path: "/Applications/Slack.app", bundleId: "com.tinyspeck.slackmacgap", version: "4.42.0", sizeBytes: 920 * MB, running: false, runningKnown: true, protected: false, canUninstall: true, uninstallMode: "trash", leftovers: [] },
    { name: "Zoom", path: "/Applications/zoom.us.app", bundleId: "us.zoom.xos", version: "6.2.0", sizeBytes: 640 * MB, running: false, runningKnown: true, protected: false, canUninstall: true, uninstallMode: "trash", leftovers: [] },
  ],
};

const rulePacks = [
  { id: "dev-toolchains", name: "开发工具链规则", version: "1.2.0", description: "覆盖主流语言工具链的缓存目录", ruleCount: 24, author: "CachePal", verified: true, installed: true, enabled: true, updateAvailable: false },
  { id: "browser-clean", name: "浏览器缓存规则", version: "2.0.1", description: "浏览器缓存与代码缓存", ruleCount: 12, verified: true, installed: false, enabled: false, updateAvailable: false },
];

const remoteStatus = { url: "https://rules.cachepal.app/index.json", defaultUrl: "https://rules.cachepal.app/index.json", custom: false, off: false, appVersion: "0.1.0", signatureEnforced: true };

const updateStatus = { state: "idle", currentVersion: "0.1.0", latestVersion: "0.1.0" };

const largeFiles = {
  taskId: "demo-large",
  roots: ["~"],
  scannedAt: now(),
  minBytes: 100 * MB,
  totalBytes: 12.4 * GB,
  totalCount: 26,
  returnedCount: 6,
  truncated: false,
  skippedCount: 2,
  entries: [
    { name: "Xcode_15.dmg", path: "~/Downloads/Xcode_15.dmg", parentPath: "~/Downloads", size: 3.8 * GB, modified: now() },
    { name: "dataset.parquet", path: "~/Documents/dataset.parquet", parentPath: "~/Documents", size: 2.1 * GB, modified: now() },
    { name: "model.safetensors", path: "~/Models/model.safetensors", parentPath: "~/Models", size: 4.6 * GB, modified: now() },
  ],
};

const duplicates = {
  taskId: "demo-dupes",
  locations: ["~"],
  minBytes: 200 * 1024,
  scannedAt: now(),
  filesScanned: 1840,
  skippedCount: 4,
  degraded: false,
  totalReclaim: 1.4 * GB,
  groupCount: 2,
  groups: [
    { id: "g1", sha256: "a1b2", bytesPerFile: 480 * MB, reclaimBytes: 480 * MB, sharedHint: "", members: [
      { path: "~/Downloads/copy-a.zip", name: "copy-a.zip", parentPath: "~/Downloads", size: 480 * MB, modified: now(), policy: "cleanable" },
      { path: "~/Documents/copy-b.zip", name: "copy-b.zip", parentPath: "~/Documents", size: 480 * MB, modified: now(), policy: "protected" },
    ] },
  ],
};

const diskVolumes = {
  denied: false,
  volumes: [{ name: "Macintosh HD", mountPoint: "/", totalBytes: 994 * GB, availableBytes: 218 * GB, usedBytes: 776 * GB }],
};

const diskFolders = { denied: false, home: "~", folders: ["Downloads", "Documents", "Library/Caches", "Projects"], recent: [] };

const cleanWorkbench = {
  groups: [
    { id: "cache", name: "缓存", total: 4.2 * GB, count: 5 },
    { id: "session", name: "会话", total: 3.0 * GB, count: 3 },
  ],
  entries: sources.flatMap((s) => s.items.map((it) => ({
    key: it.id,
    group: it.kind,
    name: it.name,
    detail: s.name,
    sizeBytes: it.sizeBytes,
    selectable: it.selectable,
    default: it.defaultChecked,
    target: s.id,
  }))),
  scannedAt: now(),
};

/** 按方法名返回演示数据；未列出的方法返回 null，表示“暂无业务实现”。 */
export function fixtureFor(method: string): unknown {
  switch (method) {
    case "SettingsService.LoadSettings":
    case "SettingsService.DefaultSettings":
      return settings;
    case "SettingsService.FDAStatus":
      return { status: 2, granted: true, detail: "已授权", isMacOS: true, categories: [] };
    case "TaskService.Disk":
      return disk;
    case "TaskService.Scan":
    case "TaskService.LastScan":
    case "TaskService.ScanFromProtocol":
    case "TaskService.ScanCustom":
      return summary();
    case "TaskService.Overview":
      return {
        device: { cpuPercent: 24, memoryPercent: 56, gpuPercent: 4, networkUploadBps: 80_000, networkDownloadBps: 240_000, diskReadBps: 1_200_000, diskWriteBps: 640_000, cpuAvailable: true, memoryAvailable: true, gpuAvailable: true, temperatureAvailable: true, networkAvailable: true, diskIOAvailable: true },
        hardware: { deviceName: "MacBook Pro", cpuName: "Apple M3 Pro", coreCount: 10, threadCount: 10, memoryBytes: 32 * GB, gpuName: "18 核图形处理器", osName: "macOS", osVersion: "26.1", arch: "arm64" },
        cleanup: { reclaimableBytes: 18.6 * GB, scannedAt: now(), sourceCount: sources.length, itemCount: sources.flatMap((s) => s.items).length },
        disk,
        disks: [{ name: "Macintosh HD", mountPoint: "/", totalBytes: 994 * GB, availableBytes: 218 * GB, usedBytes: 776 * GB, system: true }],
        updatedAt: now(),
      };
    case "TaskService.Agents":
      return agents;
    case "TaskService.ListRules":
      return sources.flatMap((s) => s.items.map((it) => ({
        id: it.id,
        name: it.name,
        category: s.category,
        impact: it.impact,
        paths: it.paths,
        risk: it.risk,
        guide: [],
        noPathDelete: false,
        source: "builtin",
        modified: false,
      })));
    case "TaskService.GetHistory":
      return history;
    case "TaskService.GetScanHistory":
      return [
        { startedAt: now(), durationMs: 4200, sourceCount: 6, itemCount: 11, reclaimableBytes: 18.6 * GB },
        { startedAt: new Date(Date.now() - 86400000).toISOString(), durationMs: 3900, sourceCount: 5, itemCount: 9, reclaimableBytes: 16.2 * GB },
      ];
    case "TaskService.RuleStats":
      return { generatedAt: now(), totalScans: 12, rules: [{ ruleId: "npm-cache", name: "npm 缓存", scans: 12, hits: 11, hitRate: 0.92, bytes: 3.6 * GB, items: 1, lastBytes: 3.6 * GB }] };
    case "TaskService.Clean":
    case "TaskService.CleanWith":
    case "CleanWorkbenchService.Clean":
      return cleanResult;
    case "TaskService.Undo":
    case "TaskService.CancelScan":
    case "UpdateService.Check":
      return true;
    case "SystemStatusService.Snapshot":
      return sample;
    case "SystemStatusService.MachineInfo":
      return machineInfo;
    case "SkillsService.List":
      return {
        dirs: ["~/.agents/skills", "~/.claude/skills", "~/.workbuddy/skills"],
        skills: [
          { dir: "~/.workbuddy/skills", name: "frontend-design", dirName: "frontend-design", description: "前端设计技能", path: "~/.workbuddy/skills/frontend-design", link: false, linkValid: true, sizeBytes: 28 * 1024, fileCount: 4, issues: [] },
          { dir: "~/.claude/skills", name: "code-reviewer", dirName: "code-reviewer", description: "代码审查", path: "~/.claude/skills/code-reviewer", link: true, linkValid: true, sizeBytes: 18 * 1024, fileCount: 3, issues: [] },
        ],
        totalBytes: 46 * 1024,
        scannedAt: now(),
      };
    case "AIAgentsService.List":
      return { agents: agents.map((a) => ({ key: a.id, name: a.name, desc: "AI 编程助手", icon: a.icon, installed: true, homePath: `~/.${a.id}`, items: [], totalBytes: (a.sessionBytes ?? 0) + (a.cacheBytes ?? 0), scannedAt: now() })), scannedAt: now(), totalBytes: 11 * GB };
    case "AIUsageService.Usage":
      return { scannedAt: now(), currency: "USD", input: 4_200_000, output: 820_000, cacheRead: 12_400_000, cacheWrite: 1_200_000, totalTokens: 18_620_000, estimatedCost: 42.6, unpricedTokens: 0, unpricedModels: [], observedModels: ["claude-sonnet-4", "gpt-5"], agents: [], models: [], budgetUSD: 0, periodDays: 30, note: "本地转录估算" };
    case "AIUsageService.Assets":
      return { scannedAt: now(), tools: agents.map((a) => ({ key: a.id, name: a.name, desc: "AI 编程助手", homePath: `~/.${a.id}`, totalBytes: 2 * GB, targetCount: 3 })), models: [], modelBytes: 4.2 * GB, note: "只读盘点" };
    case "ProcessService.List":
      return processList;
    case "StartupService.List":
      return startupList;
    case "UninstallService.List":
    case "UninstallService.CachedList":
      return apps;
    case "SlimService.List":
      return { denied: false, items: [
        { id: "hibernation", name: "休眠文件", description: "Windows 休眠镜像", warning: "禁用休眠会影响相关功能", statusText: "未分析", guide: "powercfg /h off", analyzing: false },
        { id: "pagefile", name: "页面文件", description: "虚拟内存交换文件", warning: "请勿手动删除", statusText: "系统管理", guide: "", analyzing: false },
      ] };
    case "RegistryService.Scan":
      return { denied: false, entries: [], truncated: false, totalCount: 0 };
    case "ContextMenuService.Scan":
      return { denied: false, entries: [], invalidCount: 0, scanDurationMs: 120 };
    case "RuleStoreService.ListRemotePacks":
    case "RuleStoreService.RefreshRemotePacks":
      return rulePacks;
    case "RuleStoreService.ListInstalledRulePacks":
      return rulePacks.filter((p) => p.installed).map((p) => ({ ...p, installedAt: now() }));
    case "RuleStoreService.StoreStatus":
      return remoteStatus;
    case "AppCatalogService.Info":
      return { source: "builtin", builtAt: "2026-12-01", casks: 4200, winget: 1800, zapPaths: 240, feed: "builtin", sources: [] };
    case "UpdateService.Status":
      return updateStatus;
    case "LargeFilesService.Scan":
    case "LargeFilesService.ScanCustom":
    case "LargeFilesService.Filter":
      return largeFiles;
    case "DuplicatesService.Scan":
    case "DuplicatesService.ScanCustom":
    case "DuplicatesService.GetGroups":
      return duplicates;
    case "DiskAnalysisService.Volumes":
      return diskVolumes;
    case "DiskAnalysisService.StandardFolders":
      return diskFolders;
    case "DiskAnalysisService.Result":
      return { denied: false, taskId: "demo-disk", root: "~", scannedAt: now(), totalBytes: 776 * GB, totalEntryCount: 1200, skippedCount: 8, coverage: { permissionDenied: 0, readErrors: 4, linkOrMount: 4 }, entries: [], tree: null };
    case "CleanWorkbenchService.Aggregate":
      return cleanWorkbench;
    case "WorkbenchService.ProjectsReport":
      return { projects: [], totalBytes: 0, safeBytes: 0, countsByVerdict: {}, scannedAt: now(), note: "演示数据：尚未接入 Rust 扫描" };
    case "PrivacyService.Scan":
      return { denied: false, items: [], scannedAt: now() };
    case "QuarantineService.List":
      return { items: [], scannedAt: now() };
    case "InstallerService.DefaultRoots":
      return ["~/Downloads"];
    case "InstallerService.Scan":
      return { taskId: "demo-installer", roots: ["~/Downloads"], scannedAt: now(), items: [] };
    case "RestoreCenterService.List":
      return { entries: [], undoableCount: 0, backupDirEmpty: true };
    case "AppUpdatesService.Supported":
      return true;
    case "AppUpdatesService.CachedUpdates":
      return { updates: [], scannedAt: now() };
    case "RefreshService.Actions":
      return [];
    case "RefreshService.DiskHealth":
      return { ok: true, statusText: "健康", sizeBytes: 0 };
    case "SystemOptimizationService.Scan":
      return { scanId: "demo-opt", platform: "darwin", scannedAt: Date.now(), items: [] };
    case "TaskService.ProcessDiagnostics":
      return { zombies: [], ports: [] };
    case "TaskService.PendingCleans":
      return [];
    default:
      return null;
  }
}
