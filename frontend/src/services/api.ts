import {
  DEFAULT_SCAN_CATEGORIES,
  type AgentStats,
  type CleanRecord,
  type ItemKind,
  type Regenerability,
  type ScanRecord,
  type ScanSkippedItem,
  type ScanSummary,
  type OverviewSnapshot,
  type Settings,
  type SourceCategory,
} from "./types";
import {
  TaskService,
  SettingsService,
  RuleStoreService,
  AppCatalogService,
  SystemOptimizationService,
  SystemStatusService,
  QuarantineService,
  PrivacyService,
  RestoreCenterService,
  AIUsageService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import type { SummaryDTO } from "../../bindings/github.com/HanoCode/CachePal/internal/services/models.js";
import type {
  QuarantineConfirmDTO,
  QuarantineExecuteDTO,
  QuarantineGroupDTO,
  QuarantineItemDTO,
  QuarantineListDTO,
  QuarantineOpDTO,
  QuarantinePlanDTO,
  QuarantinePreviewDTO,
  QuarantineSessionDTO,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services/models.js";
import type {
  PrivacyConfirmDTO,
  PrivacyExecuteDTO,
  PrivacyItemDTO,
  PrivacyPermissionDTO,
  PrivacyPlanDTO,
  PrivacyScanDTO,
  PrivacyUndoDTO,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services/models.js";
import type {
  MachineInfo,
  Sample as SystemSample,
} from "../../bindings/github.com/HanoCode/CachePal/internal/core/sysstatus/models.js";
import * as CustomCleanupService from "../../bindings/github.com/HanoCode/CachePal/internal/services/customcleanupservice.js";
import { WorkbenchService } from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import type {
  CustomCleanupPreferencesDTO,
  CustomCleanupRuleDTO,
  CustomScanPrepareDTO,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services/models.js";

/**
 * Service boundary — backed by the real Go TaskService over Wails. The frontend
 * stores mirror task state and never re-stat the filesystem (DESIGN.md §1, §8).
 */

// Local type mirrors for the generated DTOs (keeps the import surface small).
type Source = NonNullable<SummaryDTO["sources"]>[number];

/** Map a Go SummaryDTO to the frontend ScanSummary shape. */
function toScanSummary(dto: SummaryDTO): ScanSummary {
  return {
    disk: {
      label: dto.disk?.label ?? "系统盘",
      totalBytes: dto.disk?.totalBytes ?? 0,
      freeBytes: dto.disk?.freeBytes ?? 0,
      reclaimableBytes: dto.disk?.reclaimableBytes ?? dto.reclaimableBytes,
    },
    sources: (dto.sources ?? []).map((s: Source) => ({
      id: s.id,
      name: s.name,
      icon: "Package", // icon resolved per-category in the view
      category: (s.category as SourceCategory) || "other",
      vendor: s.vendor ?? "",
      items: (s.items ?? []).map((it) => ({
        id: it.id,
        path: (it.paths ?? [])[0] ?? "",
        paths: it.paths ?? [],
        displayName: it.name,
        bytes: it.sizeBytes,
        fileCount: it.itemCount,
        // Recency + kind + regenerability come pre-computed from the backend —
        // the frontend never re-derives risk or re-stats the filesystem (§1).
        lastUsedDaysAgo: it.lastUsedDaysAgo >= 0 ? it.lastUsedDaysAgo : null,
        kind: (it.kind as ItemKind) ?? "cache",
        regenerability: (it.regenerability as Regenerability) ?? riskToRegenerability(it.risk),
        deleteEffect: it.impact,
        impactWarning: it.impactWarning || undefined,
        selectable: it.selectable,
        defaultChecked: it.defaultChecked,
        risk: it.risk,
        guide: it.guide ?? [],
        needsReview: it.needsReview ?? false,
        rebuildCost: it.rebuildCost ?? undefined,
        rebuildCostNote: it.rebuildCostNote ?? undefined,
        requiresNetwork: it.requiresNetwork ?? false,
        shared: it.shared ?? false,
        affectsLoginState: it.affectsLoginState ?? false,
        postCleanHint: it.postCleanHint ?? undefined,
        noPathDelete: it.noPathDelete ?? false,
        // Go binding types `source` as string; narrow to the local union.
        explanation: it.explanation
          ? {
              ...it.explanation,
              source: it.explanation.source === "ai" ? "ai" : "rule",
            }
          : undefined,
      })),
      worstRegenerability: worstOf(
        (s.items ?? []).map((i) => (i.regenerability as Regenerability) ?? riskToRegenerability(i.risk)),
      ),
    })),
    reclaimableBytes: dto.reclaimableBytes,
    scannedAt: dto.scannedAt,
    cancelled: dto.cancelled ?? false,
    history: [],
    coverage: dto.coverage
      ? {
          skippedCount: dto.coverage.skippedCount,
          permissionDenied: dto.coverage.permissionDenied,
          readErrors: dto.coverage.readErrors,
          excluded: dto.coverage.excluded,
          truncated: dto.coverage.truncated,
          items: (dto.coverage.items ?? []).map((it) => ({
            path: it.path,
            reason: it.reason as ScanSkippedItem["reason"],
          })),
        }
      : undefined,
  };
}

/**
 * Map a core 7-level Risk to the 3-value regenerability the UI colors by.
 * MUST stay identical to Go's regenerabilityFor (internal/services/task_dto.go):
 * safe → regenerable; sensitive/regret → redownload; the rest → destructive.
 * The backend pre-computes `regenerability` per item; this is the fallback
 * for agents DTOs and malformed payloads only.
 */
function riskToRegenerability(risk: string): "regenerable" | "redownload" | "destructive" {
  switch (risk) {
    case "safe":
      return "regenerable";
    case "sensitive":
    case "regret":
      return "redownload";
    default:
      // confirm/unknown/measure_only/protected → destructive for color
      return "destructive";
  }
}

function worstOf(vals: ("regenerable" | "redownload" | "destructive")[]) {
  const rank = { regenerable: 0, redownload: 1, destructive: 2 } as const;
  return vals.reduce((w, v) => (rank[v] > rank[w] ? v : w), "regenerable" as const);
}

export async function fetchScanSummary(): Promise<ScanSummary> {
  const dto = await TaskService.Scan();
  return toScanSummary(dto);
}

/** 中断进行中的主缓存扫描；返回是否有扫描被取消。 */
export async function cancelScanSummary(): Promise<boolean> {
  return TaskService.CancelScan() as unknown as Promise<boolean>;
}

/** 系统状态：与菜单栏弹窗共用同一份后端采样，界面不做二次计算。 */
export async function fetchSystemSnapshot(): Promise<SystemSample> {
  return SystemStatusService.Snapshot();
}

export async function fetchMachineInfo(): Promise<MachineInfo> {
  return SystemStatusService.MachineInfo();
}

export async function fetchOverview(): Promise<OverviewSnapshot> {
  const dto = await TaskService.Overview();
  return {
    device: {
      cpuPercent: dto.device?.cpuPercent ?? 0,
      memoryPercent: dto.device?.memoryPercent ?? 0,
      gpuPercent: dto.device?.gpuPercent ?? undefined,
      cpuTemperatureC: dto.device?.cpuTemperatureC ?? undefined,
      networkUploadBps: dto.device?.networkUploadBps ?? 0,
      networkDownloadBps: dto.device?.networkDownloadBps ?? 0,
      diskReadBps: dto.device?.diskReadBps ?? 0,
      diskWriteBps: dto.device?.diskWriteBps ?? 0,
      cpuAvailable: dto.device?.cpuAvailable ?? false,
      memoryAvailable: dto.device?.memoryAvailable ?? false,
      gpuAvailable: dto.device?.gpuAvailable ?? false,
      temperatureAvailable: dto.device?.temperatureAvailable ?? false,
      networkAvailable: dto.device?.networkAvailable ?? false,
      diskIOAvailable: dto.device?.diskIOAvailable ?? false,
    },
    hardware: dto.hardware,
    cleanup: dto.cleanup,
    disk: {
      label: dto.disk?.label ?? "系统盘",
      totalBytes: dto.disk?.totalBytes ?? 0,
      freeBytes: dto.disk?.freeBytes ?? 0,
      reclaimableBytes: dto.disk?.reclaimableBytes ?? 0,
    },
    disks: (dto.disks ?? []).map((d) => ({
      name: d.name,
      mountPoint: d.mountPoint,
      totalBytes: d.totalBytes ?? 0,
      availableBytes: d.availableBytes ?? 0,
      usedBytes: d.usedBytes ?? 0,
      system: d.system === true,
    })),
    updatedAt: dto.updatedAt,
  };
}

/** 上次成功扫描的结果（后端持久化文件）；null = 尚未扫描或文件不可用。 */
export async function fetchLastScan(): Promise<ScanSummary | null> {
  const dto = await TaskService.LastScan();
  if (!dto?.scannedAt) return null;
  return toScanSummary(dto);
}

/** Per-agent breakdown for the Agents view. Returns null when nothing scanned yet. */
export async function fetchAgents(): Promise<AgentStats[] | null> {
  const agents = await TaskService.Agents();
  if (!agents || agents.length === 0) return null;
  return agents.map((a) => ({
    id: a.id,
    name: a.name,
    icon: a.icon,
    sessionBytes: a.sessionBytes > 0 ? a.sessionBytes : null,
    cacheBytes: a.cacheBytes > 0 ? a.cacheBytes : null,
    modelBytes: a.modelBytes > 0 ? a.modelBytes : null,
    lastActiveDaysAgo: 0,
    worstRegenerability: riskToRegenerability(a.worstRegenerability),
  }));
}

/** 规则明细页的一条规则摘要。 */
export interface RuleInfo {
  id: string;
  name: string;
  category: string;
  impact: string;
  impactWarning?: string;
  paths: string[];
  risk: string;
  guide: string[];
  noPathDelete: boolean;
  /** builtin = 内置规则；custom = 自定义目录规则；pack = 已启用的远程规则包。 */
  source: "builtin" | "custom" | "pack";
  /** 内置规则存在本地覆盖文件；开关关闭时可能尚未生效。 */
  modified: boolean;
}

export type OptimizationItem = {
  id: string; category: string; risk: "standard" | "caution" | "high"; name: string;
  description: string; optimized: boolean; available: boolean; requiresRestart: boolean; requiresElevation: boolean;
};
export type OptimizationCatalog = { scanId: string; platform: string; scannedAt: number; cancelled?: boolean; items: OptimizationItem[] };
export type OptimizationChange = { id: string; target: "optimized" | "default" };
export type OptimizationPresetMode = "unchanged" | "smart" | "performance" | "privacy";
export type OptimizationPreset = { mode: OptimizationPresetMode | "manual"; ids: string[] };

export async function fetchSystemOptimization(): Promise<OptimizationCatalog> {
  const dto = await SystemOptimizationService.Scan();
  return { scanId: dto.scanId, platform: dto.platform, scannedAt: dto.scannedAt, cancelled: dto.cancelled ?? false, items: (dto.items ?? []).map((item) => ({
    id: item.id, category: item.category, risk: item.risk as OptimizationItem["risk"], name: item.name,
    description: item.description, optimized: item.optimized, available: item.available,
    requiresRestart: item.requiresRestart, requiresElevation: item.requiresElevation,
  })) };
}

/** 方案期望状态由后端计算（分类与基线语义在 core），前端只渲染草稿。 */
/** 中断进行中的系统优化扫描。 */
export async function cancelSystemOptimizationScan(): Promise<boolean> {
  return SystemOptimizationService.CancelScan() as unknown as Promise<boolean>;
}

export async function fetchSystemOptimizationPreset(scanId: string, mode: OptimizationPresetMode): Promise<OptimizationPreset> {
  const dto = await SystemOptimizationService.Preset(scanId, mode);
  return { mode: (dto.mode as OptimizationPreset["mode"]) ?? mode, ids: dto.ids ?? [] };
}

export async function prepareSystemOptimization(scanId: string, changes: OptimizationChange[]) {
  return SystemOptimizationService.Prepare(scanId, changes);
}

export async function executeSystemOptimization(planId: string) {
  return SystemOptimizationService.Execute(planId);
}

/** 当前生效的全部规则（内置 + 自定义目录），只读。 */
export async function fetchRules(): Promise<RuleInfo[]> {
  const list = (await TaskService.ListRules()) ?? [];
  return list.map((r) => ({
    id: r.id,
    name: r.name,
    category: r.category,
    impact: r.impact,
    impactWarning: r.impactWarning || undefined,
    paths: r.paths ?? [],
    risk: r.risk ?? "unknown",
    guide: r.guide ?? [],
    noPathDelete: r.noPathDelete === true,
    source: r.source === "custom" || r.source === "pack" ? r.source : "builtin",
    modified: r.modified === true,
  }));
}

/** 新增自定义规则，固定追加到自定义规则目录下的 custom.toml；返回空串表示成功。 */
export async function createCustomRule(input: {
  name: string;
  impact: string;
  category: string;
  risk: string;
  mode: string;
  paths: string[];
}): Promise<string> {
  return (await TaskService.CreateCustomRule(input)) as unknown as string;
}

/** 保存内置规则覆盖；返回空串表示成功，否则为错误提示。 */
export async function saveBuiltinRuleEdit(edit: {
  id: string;
  name: string;
  impact: string;
  category: string;
  risk: string;
  paths: string[];
}): Promise<string> {
  return (await TaskService.SaveBuiltinRuleEdit(edit)) as unknown as string;
}

/** 重置内置规则覆盖，恢复内置原样。 */
export async function resetBuiltinRuleEdit(id: string): Promise<string> {
  return (await TaskService.ResetBuiltinRuleEdit(id)) as unknown as string;
}

/** 远程规则包在列表中的一条记录。 */
export interface RemotePackInfo {
  id: string;
  name: string;
  version: string;
  description: string;
  author?: string;
  homepage?: string;
  ruleCount: number;
  category?: string;
  tags?: string[];
  platforms?: string[];
  verified: boolean;
  warnings?: string[];
  installed: boolean;
  installedVersion?: string;
  enabled: boolean;
  updateAvailable: boolean;
  /** 非空表示本机不能安装或更新（撤回 / 客户端版本过低 / 平台不符）。 */
  blocked?: string;
  revoked: boolean;
}

/** 远程商店数据源状态：实际地址、官方默认地址、是否关闭、版本门槛。 */
export interface RuleStoreStatus {
  url: string;
  defaultUrl: string;
  custom: boolean;
  off: boolean;
  appVersion: string;
  signatureEnforced: boolean;
}

/** 规则包预览里的一条规则：本机落点与体积。 */
export interface RulePackRulePreview {
  id: string;
  name: string;
  risk: string;
  category?: string;
  platforms?: string[];
  paths?: string[];
  targets?: string[];
  measuredBytes: number;
  discover: boolean;
}

/** 安装/更新前的预览：装什么、写到哪里、多大、装完是否启用。 */
export interface RulePackPreview {
  pack: RemotePackInfo;
  manifest: { id: string; name: string; version: string; description?: string; author?: string };
  rules: RulePackRulePreview[];
  conflicts: string[];
  unknownPaths: string[];
  totalBytes: number;
  wouldEnable: boolean;
  verified: boolean;
}

export interface InstalledPackInfo {
  id: string;
  name: string;
  version: string;
  description?: string;
  author?: string;
  source?: string;
  installedAt: string;
  enabled: boolean;
  ruleCount: number;
  verified: boolean;
  revoked: boolean;
}

function mapRemotePack(p: {
  id: string; name: string; version: string; description: string;
  author?: string; homepage?: string; ruleCount: number;
  category?: string; tags?: string[] | null; platforms?: string[] | null;
  verified?: boolean; warnings?: string[] | null; blocked?: string; revoked?: boolean;
  installed: boolean; installedVersion?: string; enabled: boolean; updateAvailable: boolean;
}): RemotePackInfo {
  return {
    id: p.id, name: p.name, version: p.version, description: p.description,
    author: p.author || undefined, homepage: p.homepage || undefined,
    ruleCount: p.ruleCount ?? 0,
    category: p.category || undefined,
    tags: p.tags?.length ? p.tags : undefined,
    platforms: p.platforms?.length ? p.platforms : undefined,
    verified: p.verified === true,
    warnings: p.warnings?.length ? p.warnings : undefined,
    installed: p.installed === true,
    installedVersion: p.installedVersion || undefined, enabled: p.enabled === true,
    updateAvailable: p.updateAvailable === true,
    blocked: p.blocked || undefined,
    revoked: p.revoked === true,
  };
}

/** 远程清单（失败时由后端回退缓存或内置清单）。 */
export async function fetchRemotePacks(refresh = false): Promise<RemotePackInfo[]> {
  const fn = refresh ? RuleStoreService.RefreshRemotePacks : RuleStoreService.ListRemotePacks;
  return ((await fn()) ?? []).map(mapRemotePack);
}

export async function fetchInstalledPacks(): Promise<InstalledPackInfo[]> {
  return ((await RuleStoreService.ListInstalledRulePacks()) ?? []).map((p) => ({
    id: p.id, name: p.name, version: p.version, description: p.description || undefined,
    author: p.author || undefined, source: p.source || undefined,
    installedAt: p.installedAt, enabled: p.enabled === true, ruleCount: p.ruleCount ?? 0,
    verified: p.verified === true, revoked: p.revoked === true,
  }));
}

export async function chooseRulePackFile(): Promise<string> {
  return (await RuleStoreService.ChooseRulePackFile()) as unknown as string;
}

export async function importLocalRulePack(path: string): Promise<string> {
  return (await RuleStoreService.InstallLocalRulePack(path)) as unknown as string;
}

export async function downloadRulePack(id: string): Promise<string> {
  return (await RuleStoreService.DownloadAndInstallRulePack(id)) as unknown as string;
}

/** 远程商店数据源状态（不联网）。 */
export async function fetchRuleStoreStatus(): Promise<RuleStoreStatus> {
  const st = await RuleStoreService.StoreStatus();
  return {
    url: st.url ?? "", defaultUrl: st.defaultUrl ?? "", custom: st.custom === true,
    off: st.off === true, appVersion: st.appVersion ?? "",
    signatureEnforced: st.signatureEnforced === true,
  };
}

/** 下载并解析规则包但不安装：返回本机落点与体积，供安装确认使用。 */
export async function previewRulePack(id: string): Promise<RulePackPreview> {
  const raw = await RuleStoreService.PreviewRulePack(id);
  return {
    pack: mapRemotePack(raw.pack),
    manifest: raw.manifest,
    rules: (raw.rules ?? []).map((r) => ({
      id: r.id, name: r.name, risk: r.risk, category: r.category || undefined,
      platforms: r.platforms?.length ? r.platforms : undefined,
      paths: r.paths?.length ? r.paths : undefined,
      targets: r.targets?.length ? r.targets : undefined,
      measuredBytes: r.measuredBytes ?? 0, discover: r.discover === true,
    })),
    conflicts: raw.conflicts ?? [],
    unknownPaths: raw.unknownPaths ?? [],
    totalBytes: raw.totalBytes ?? 0,
    wouldEnable: raw.wouldEnable === true,
    verified: raw.verified === true,
  };
}

export async function uninstallRulePack(id: string): Promise<string> {
  return (await RuleStoreService.UninstallRulePack(id)) as unknown as string;
}

export async function setRulePackEnabled(id: string, enabled: boolean): Promise<string> {
  return (await RuleStoreService.SetRulePackEnabled(id, enabled)) as unknown as string;
}

// ── 软件信息库（Homebrew Cask / winget 元数据）──────────────────────────────

/** 软件信息库的数据来源与许可署名。 */
export interface AppCatalogSource {
  id: string;
  name: string;
  url: string;
  license: string;
  copyright: string;
}

/** 软件信息库状态。 */
export interface AppCatalogInfo {
  source: "builtin" | "remote" | string;
  builtAt: string;
  casks: number;
  winget: number;
  zapPaths: number;
  sha256?: string;
  fetchedAt?: string;
  feed: string;
  sources: AppCatalogSource[];
}

/** 与 Go 端 appcatalog.Source 对应的 DTO（Wails 生成类型）。 */
interface AppCatalogSourceDTO {
  id?: string; name?: string; url?: string; license?: string; copyright?: string;
}

function mapCatalogInfo(dto: {
  source?: string; builtAt?: string; casks?: number; winget?: number; zapPaths?: number;
  sha256?: string; fetchedAt?: string; feed?: string;
  sources?: (AppCatalogSourceDTO | null)[] | null;
}): AppCatalogInfo {
  return {
    source: dto?.source || "builtin",
    builtAt: dto?.builtAt || "",
    casks: dto?.casks ?? 0,
    winget: dto?.winget ?? 0,
    zapPaths: dto?.zapPaths ?? 0,
    sha256: dto?.sha256 || undefined,
    fetchedAt: dto?.fetchedAt || undefined,
    feed: dto?.feed || "",
    sources: (dto?.sources ?? []).filter((s): s is AppCatalogSourceDTO => !!s).map((s) => ({
      id: s.id || "", name: s.name || "", url: s.url || "",
      license: s.license || "", copyright: s.copyright || "",
    })),
  };
}

/** 读取当前生效的软件信息库状态（只读，不发网络请求）。 */
export async function fetchAppCatalogInfo(): Promise<AppCatalogInfo> {
  return mapCatalogInfo(await AppCatalogService.Info());
}

/** 在线更新软件信息库；下载内容必须通过 SHA-256 校验才会生效。 */
export async function updateAppCatalog(): Promise<AppCatalogInfo> {
  return mapCatalogInfo(await AppCatalogService.Update());
}

/** 删除已下载的数据包，回退到随安装包分发的中文内置库。 */
export async function resetAppCatalog(): Promise<AppCatalogInfo> {
  return mapCatalogInfo(await AppCatalogService.Reset());
}

/** 本地累计的规则命中率（来自 GUI 扫描，不影响清理决策）。 */
export interface RuleStat {
  ruleId: string;
  name?: string;
  scans: number;
  hits: number;
  hitRate: number;
  bytes: number;
  items: number;
  lastBytes: number;
  lastHitAt?: string;
}

export interface RuleStatsReport {
  generatedAt?: string;
  totalScans: number;
  rules: RuleStat[];
}

export async function fetchRuleStats(): Promise<RuleStatsReport> {
  const rep = await TaskService.RuleStats();
  return {
    generatedAt: rep?.generatedAt ?? undefined,
    totalScans: rep?.totalScans ?? 0,
    rules: (rep?.rules ?? []).map((r) => ({
      ruleId: r.ruleId,
      name: r.name ?? undefined,
      scans: r.scans,
      hits: r.hits,
      hitRate: r.hitRate,
      bytes: r.bytes,
      items: r.items,
      lastBytes: r.lastBytes,
      lastHitAt: r.lastHitAt ?? undefined,
    })),
  };
}

export async function fetchHistory(): Promise<CleanRecord[]> {
  const hist = (await TaskService.GetHistory()) ?? [];
  return hist.map((h) => ({
    id: h.id,
    startedAt: h.startedAt,
    sources: [],
    reclaimedBytes: h.reclaimedBytes,
    deletedCount: h.deletedCount,
    skippedCount: h.skippedCount,
    failedCount: h.failedCount,
    method: (h.method === "permanent" ? "permanent" : "trash") as "trash" | "permanent",
    results: (h.results ?? []).map((r) => ({
      label: r.ruleId,
      status: (r.status === "failed" ? "failed" : r.status === "skipped" ? "skipped" : "deleted") as
        | "deleted"
        | "skipped"
        | "failed",
      note: r.note,
    })),
    undoable: h.undoable,
    spaceReconcile: h.spaceReconcile
      ? {
          estimatedBytes: h.spaceReconcile.estimatedBytes,
          actualBytes: h.spaceReconcile.actualBytes,
          note: h.spaceReconcile.note ?? undefined,
        }
      : undefined,
    snapshot: (h.snapshot ?? []).map((entry) => ({
      ruleId: entry.ruleId ?? undefined,
      originalPath: entry.originalPath,
      trashedName: entry.trashedName ?? undefined,
      sizeBytes: entry.sizeBytes,
      movedAt: entry.movedAt ?? undefined,
    })),
    snapshotCount: h.snapshotCount ?? h.snapshot?.length ?? 0,
    // 后端 Source 覆盖五个模块；空值（旧记录）回填为深度清理。
    source: (["uninstall", "largefiles", "duplicates", "diskanalysis"].includes(h.source ?? "")
      ? h.source
      : "clean") as CleanRecord["source"],
  }));
}

/** 清空全部空间变化历史（只清记录，不触碰回收站或用户文件）。 */
export async function clearSpaceHistory(): Promise<void> {
  await TaskService.ClearSpaceHistory();
}

/** 扫描历史：每次成功扫描的记录（最新在前），条数由设置 scanHistoryCount 控制。 */
export async function fetchScanHistory(): Promise<ScanRecord[]> {
  const list = (await TaskService.GetScanHistory()) ?? [];
  return list.map((s) => ({
    startedAt: s.startedAt,
    durationMs: s.durationMs,
    sourceCount: s.sourceCount,
    itemCount: s.itemCount,
    reclaimableBytes: s.reclaimableBytes,
  }));
}

/** Clean the given rule IDs; every moved path lands in the OS trash (reversible). */
export async function cleanItems(
  itemIds: string[],
  confirmMeasureOnly = false,
): Promise<{
  taskId: string;
  reclaimed: number;
  method: string;
  undoable: boolean;
  deletedCount: number;
  skippedCount: number;
  failedCount: number;
} | null> {
  const res = await TaskService.Clean(itemIds, confirmMeasureOnly);
  return {
    taskId: res.taskId,
    reclaimed: res.reclaimed,
    method: res.method,
    undoable: res.undoable,
    deletedCount: res.deletedCount,
    skippedCount: res.skippedCount,
    failedCount: res.failedCount,
  };
}

/** 明细页的一层子项（文件或文件夹），由后端按需只读列出。 */
export interface ChildEntry {
  /** 选择键：规则 ID + 分隔符 + 绝对路径。 */
  key: string;
  ruleId: string;
  path: string;
  name: string;
  isDir: boolean;
  sizeBytes: number;
  itemCount: number;
}

/**
 * 列出某规则下每个路径的直接子项。dirPath 为空时列出规则根下的一层；
 * 传入已列出的子目录路径可逐级下钻。后端会把结果登记为快照，
 * 之后清理子项键时只接受这些已登记的路径。
 */
export async function listChildren(ruleId: string, dirPath = ""): Promise<ChildEntry[]> {
  const list = (await TaskService.ListChildren(ruleId, dirPath)) ?? [];
  return list.map((c) => ({
    key: c.key,
    ruleId: c.ruleId,
    path: c.path,
    name: c.name,
    isDir: c.isDir,
    sizeBytes: c.sizeBytes,
    itemCount: c.itemCount,
  }));
}

/** Undo one clean run, restoring its files from the OS trash. */
export async function undoClean(taskId: string): Promise<boolean> {
  return TaskService.Undo(taskId);
}

/* ── Restore center ────────────────────────────────────────────────────── */

export interface RestoreCenterEntry {
  kind: "clean" | "backup";
  taskId?: string;
  startedAt?: string;
  original?: string;
  trashedName?: string;
  location?: string;
  checkedAt?: string;
  source?: string;
  exists: boolean;
  undoable: boolean;
}

export interface RestoreCenterReport {
  entries: RestoreCenterEntry[];
  undoableCount: number;
  backupDirEmpty: boolean;
}

export async function fetchRestoreCenter(): Promise<RestoreCenterReport> {
  const rep = await RestoreCenterService.List();
  return {
    entries: (rep.entries ?? []).map((e) => ({
      kind: e.kind === "backup" ? "backup" : "clean",
      taskId: e.taskId ?? undefined,
      startedAt: e.startedAt ?? undefined,
      original: e.original ?? undefined,
      trashedName: e.trashedName ?? undefined,
      location: e.location ?? undefined,
      checkedAt: e.checkedAt ?? undefined,
      source: e.source ?? undefined,
      exists: e.exists,
      undoable: e.undoable,
    })),
    undoableCount: rep.undoableCount ?? 0,
    backupDirEmpty: rep.backupDirEmpty ?? true,
  };
}

export async function undoRestoreCenter(taskId: string): Promise<string> {
  return RestoreCenterService.Undo(taskId);
}

export async function openRestoreBackup(location: string): Promise<string> {
  return RestoreCenterService.OpenBackupLocation(location);
}

/* ── Settings ─────────────────────────────────────────────────────────────────── */

// Kept for the store's initial value; the backend owns persistence.
export const defaultSettings: Settings = {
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
  scanCategories: [...DEFAULT_SCAN_CATEGORIES],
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
  skillDirs: [
    "~/.agents/skills",
    "~/.claude/skills",
    "~/.codex/skills",
    "~/.config/opencode/skills",
    "~/.workbuddy/skills",
  ],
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

  // 系统维护模块：全部默认开（覆盖 docs/sysmaint-design.md 原「默认关」约束）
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
  aiApiKey: "", // 用户提供的 API Key，仅发送到配置的 endpoint（字段名对齐绑定模型 aiApiKey）
  aiReasoning: "default",
  aiTemperature: null, // 服务商默认
  aiMaxTokens: null, // 服务商默认
  aiTimeoutMs: 600000,
  aiBatchSize: 20,
  aiCustomHeaders: [],
  modelPrices: [],
  modelBudgetUSD: 0,
  
  // AI Analysis扩展功能默认设置
  aiAnalysisEnabled: false,
  aiAnalysisTypes: ["cache", "memory", "startup", "security"],
  aiDefaultProvider: "ollama",
  aiPersonalization: false,
  aiFeedbackEnabled: true,
  aiCacheTTL: 60, // 1小时
  aiConcurrentAnalyses: 3,
  aiSendSystemInfo: false,
  aiSendUsageHistory: false,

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

/** 启动时读取磁盘容量：不触发扫描，只取系统卷 total/free。 */
export async function fetchDisk(): Promise<{ label: string; totalBytes: number; freeBytes: number; reclaimableBytes: number }> {
  return (await TaskService.Disk()) as unknown as {
    label: string;
    totalBytes: number;
    freeBytes: number;
    reclaimableBytes: number;
  };
}

/** Load settings from the Go SettingsService (falls back to defaults). */
export async function loadSettings(): Promise<Settings> {
  return (await SettingsService.LoadSettings()) as unknown as Settings;
}

/** Persist settings via the Go SettingsService. */
export async function saveSettings(settings: Settings): Promise<void> {
  await SettingsService.SaveSettings(settings as never);
}

/** 用系统文件管理器打开目录；返回空串表示成功，否则为错误信息。 */
export async function openPath(path: string): Promise<string> {
  return (await SettingsService.OpenPath(path)) as unknown as string;
}

export async function openFile(path: string): Promise<string> {
  return (await SettingsService.OpenFile(path)) as unknown as string;
}

/* ── Cleanup settings import / export ───────────────────────────────────── */

export interface CleanupSettingsPreview {
  ok: boolean;
  message?: string;
  scanRoots: string[] | null;
  scanCategories: string[] | null;
  ignoredRuleIds: string[] | null;
  method: string;
  sysmaintEnabled: boolean;
}

/** Export transferable cleanup settings through a native save dialog. */
export async function exportCleanupSettings(): Promise<string> {
  return (await SettingsService.ExportCleanupSettings()) as unknown as string;
}

/** Read an exported cleanup-settings file and return a confirmable preview. */
export async function previewCleanupSettingsImport(): Promise<CleanupSettingsPreview> {
  return (await SettingsService.ImportCleanupSettingsPreview()) as unknown as CleanupSettingsPreview;
}

/** Apply an already confirmed cleanup-settings preview. */
export async function applyCleanupSettingsImport(preview: CleanupSettingsPreview): Promise<string> {
  // CleanupSettingsPreview 的可选字段用 null 表未设置；绑定 DTO 用 []，两侧语义一致，仅类型不同。
  return (await SettingsService.ApplyCleanupSettingsImport(preview as never)) as unknown as string;
}

/* ── 技能管理（SkillsService）───────────────────────────────────────────────── */

import {
  SkillsService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import type {
  SkillsList,
  SkillTrashResult,
  SkillOrigin,
  SkillUpdate,
  SkillVersion,
  SkillInstallTarget,
  SkillCatalogEntry,
  SkillDiscoveryEntry,
  SkillCatalogInstallResult,
  SkillUpgradeRequest,
  SkillUpgradeResult,
} from "./types";

/** 扫描技能目录，返回清单（skillsManagement 关闭时为空清单）。 */
export async function fetchSkills(): Promise<SkillsList> {
  const dto = (await SkillsService.List()) as unknown as SkillsList;
  // Go omits empty slices (omitempty), so `issues` may be absent on most skills.
  // Normalize here: SkillRow iterates it directly and a null would white-screen.
  return {
    ...dto,
    dirs: dto.dirs ?? [],
    skills: (dto.skills ?? []).map((s) => ({ ...s, issues: s.issues ?? [] })),
  };
}

/** 把勾选的技能移入系统回收站；只接受已识别条目的绝对路径。 */
export async function trashSkills(paths: string[]): Promise<SkillTrashResult> {
  const dto = (await SkillsService.Trash(paths)) as unknown as SkillTrashResult;
  return { ...dto, items: dto.items ?? [] };
}

/** 从回收站还原一次技能移除。 */
export async function undoSkillTrash(taskId: string): Promise<boolean> {
  return SkillsService.Undo(taskId) as unknown as Promise<boolean>;
}

/** 技能根目录（可安装目标）。 */
export async function listSkillInstallTargets(): Promise<SkillInstallTarget[]> {
  return ((await SkillsService.ListSkillInstallTargets()) ?? []) as unknown as SkillInstallTarget[];
}

/** 浏览 GitHub 仓库中含 SKILL.md 的技能目录。 */
export async function browseSkillRepository(repo: string, ref: string, subdir: string): Promise<SkillCatalogEntry[]> {
  return ((await SkillsService.BrowseSkillRepository(repo, ref, subdir)) ?? []) as unknown as SkillCatalogEntry[];
}

/** 搜索 skills.sh。 */
export async function searchSkillCatalog(query: string): Promise<SkillDiscoveryEntry[]> {
  return ((await SkillsService.SearchSkillCatalog(query)) ?? []) as unknown as SkillDiscoveryEntry[];
}

/** 把选中的技能树安装到所选技能根目录。 */
export async function installCatalogSkill(origin: SkillOrigin, dirs: string[]): Promise<SkillCatalogInstallResult[]> {
  // 绑定模型的 remote/tree 为必填字符串；本地类型允许缺省，缺省时补空串。
  const payload = { ...origin, remote: origin.remote ?? "", tree: origin.tree ?? "" };
  return ((await SkillsService.InstallCatalogSkill(payload, dirs)) ?? []) as unknown as SkillCatalogInstallResult[];
}

/** 给现有技能目录绑定上游来源（内容保持原样）。 */
export async function bindCatalogSkillSource(folder: string, origin: SkillOrigin): Promise<SkillUpdate> {
  const payload = { ...origin, remote: origin.remote ?? "", tree: origin.tree ?? "" };
  return (await SkillsService.BindCatalogSkillSource(folder, payload)) as unknown as SkillUpdate;
}

/** 列出保存的技能版本（folder 为空 = 全部）。 */
export async function listSkillHistory(folder = ""): Promise<SkillVersion[]> {
  return ((await SkillsService.ListSkillHistory(folder)) ?? []) as unknown as SkillVersion[];
}

/** 恢复一个技能版本到原始路径；路径被占用时需 replace 确认。 */
export async function restoreSkillVersion(id: string, replace: boolean): Promise<void> {
  await SkillsService.RestoreSkillVersion(id, replace);
}

/** 离线列出有来源的技能（不访问网络）。 */
export async function listSkillOrigins(): Promise<SkillUpdate[]> {
  return ((await SkillsService.ListSkillOrigins()) ?? []) as unknown as SkillUpdate[];
}

/** 检查技能更新。 */
export async function checkSkillUpdates(): Promise<SkillUpdate[]> {
  return ((await SkillsService.CheckSkillUpdates()) ?? []) as unknown as SkillUpdate[];
}

/** 取消技能更新检查（取消后本次结果丢弃，保留上次列表）。 */
export async function cancelSkillUpdateCheck(): Promise<boolean> {
  return SkillsService.CancelSkillUpdateCheck() as unknown as Promise<boolean>;
}

/** 升级技能到其来源。 */
export async function upgradeSkills(reqs: SkillUpgradeRequest[]): Promise<SkillUpgradeResult[]> {
  return ((await SkillsService.UpgradeSkills(reqs)) ?? []) as unknown as SkillUpgradeResult[];
}

/* ── AI 工具（AIAgentsService）─────────────────────────────────────────────── */

import {
  AIAgentsService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import type {
  AiAgentsList,
  AiTrashResult,
  AiUsage,
  AiAssets,
  McpDeclarations,
} from "./types";

/* ── AI 系统分析（AiExplainService）──────────────────────────────────────────── */

import {
  AiExplainService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import type {
  SystemAnalysisRequest,
  SystemAnalysisResult,
} from "./types";

/** 扫描 AI agent。stage="agents" 只返回安装状态；"details" 返回缓存等明细。 */
export async function fetchAiAgents(stage: "agents" | "details" = "details"): Promise<AiAgentsList> {
  const dto = (await AIAgentsService.List(stage)) as unknown as AiAgentsList;
  return {
    ...dto,
    agents: (dto.agents ?? []).map((a) => ({ ...a, items: a.items ?? [] })),
  };
}

/** 读取 Claude Desktop MCP 声明；只读字段名，不读取密钥值。 */
export async function fetchMcpDeclarations(): Promise<McpDeclarations> {
  const dto = (await AIAgentsService.MCPDeclarations()) as unknown as McpDeclarations;
  return { ...dto, servers: dto.servers ?? [] };
}

/** 把勾选条目移入系统回收站；只接受已识别条目的绝对路径。 */
export async function trashAiItems(paths: string[]): Promise<AiTrashResult> {
  const dto = (await AIAgentsService.Trash(paths)) as unknown as AiTrashResult;
  return { ...dto, items: dto.items ?? [] };
}

/** 从回收站还原一次 AI 工具清理。 */
export async function undoAiTrash(taskId: string): Promise<boolean> {
  return AIAgentsService.Undo(taskId) as unknown as Promise<boolean>;
}

/** 读取本地会话转录的 token 用量，按模型设置里的单价折算估算花费。
 *  periodDays > 0 时只统计该时间窗（按转录行时间戳）；0 表示全部。 */
export async function fetchAiUsage(periodDays = 30): Promise<AiUsage> {
  const dto = (await AIUsageService.Usage(periodDays)) as unknown as Partial<AiUsage> & { tokens?: number };
  return {
    scannedAt: dto.scannedAt ?? new Date().toISOString(),
    currency: dto.currency ?? "USD",
    input: dto.input ?? 0,
    output: dto.output ?? 0,
    cacheRead: dto.cacheRead ?? 0,
    cacheWrite: dto.cacheWrite ?? 0,
    totalTokens: dto.totalTokens ?? dto.tokens ?? 0,
    estimatedCost: dto.estimatedCost ?? 0,
    unpricedTokens: dto.unpricedTokens ?? 0,
    unpricedModels: dto.unpricedModels ?? [],
    observedModels: dto.observedModels ?? [],
    agents: dto.agents ?? [],
    models: dto.models ?? [],
    budgetUSD: dto.budgetUSD ?? 0,
    periodDays: dto.periodDays ?? periodDays,
    note: dto.note ?? "",
  };
}

/** 只读盘点已安装的 AI 软件与本地模型。 */
export async function fetchAiAssets(): Promise<AiAssets> {
  const dto = (await AIUsageService.Assets()) as unknown as AiAssets;
  return {
    ...dto,
    tools: dto.tools ?? [],
    models: dto.models ?? [],
  };
}

/* ── AI 系统分析 API ─────────────────────────────────────────────────────────── */

/**
 * 分析系统问题并提供AI建议
 * @param request 系统分析请求
 * @returns 分析结果
 */
export async function analyzeSystem(request: SystemAnalysisRequest): Promise<SystemAnalysisResult> {
  try {
    // 调用Go后端的AnalyzeSystem方法
    const result = await AiExplainService.AnalyzeSystem(request);
    return {
      requestId: result.requestId || `req_${Date.now()}`,
      analysis: result.analysis || "AI分析完成",
      suggestions: (result.suggestions || []).map(suggestion => ({
        title: suggestion.title,
        description: suggestion.description,
        action: suggestion.action,
        target: suggestion.target,
        confidence: suggestion.confidence || 75,
      })),
      metrics: result.metrics || {},
    };
  } catch (error) {
    console.error("AI系统分析失败:", error);
    
    // 失败时返回降级建议
    return {
      requestId: `req_fallback_${Date.now()}`,
      analysis: "AI分析暂时不可用，以下是常规建议：",
      suggestions: [], // getFallbackSuggestions(request.analysisType), // 暂时禁用
      metrics: {
        "分析状态": "降级模式",
        "建议类型": "常规建议",
      },
    };
  }
}

/** 获取降级建议 */
// TODO: 暂时注释此函数，待AI功能完善后再启用
// function getFallbackSuggestions(analysisType: string): SystemSuggestion[] {
//   const suggestionsMap: Record<string, SystemSuggestion[]> = {
//     "startup/slow": [
//       {
//         title: "检查启动项",
//         description: "在启动项页面查看并管理开机自启动的应用",
//         action: "navigate_to",
//         target: "startup",
//         confidence: 80,
//       },
//       {
//         title: "清理系统缓存",
//         description: "运行系统清理扫描以释放空间",
//         action: "run_scan",
//         target: "system_cleanup",
//         confidence: 70,
//       },
//     ],
//     "performance/bottleneck": [
//       {
//         title: "查看进程",
//         description: "检查当前运行的进程和资源占用情况",
//         action: "navigate_to",
//         target: "process",
//         confidence: 85,
//       },
//       {
//         title: "运行系统优化",
//         description: "执行系统优化扫描以提升性能",
//         action: "run_scan",
//         target: "optimization",
//         confidence: 75,
//       },
//     ],
//     "cleanup/safe": [
//       {
//         title: "清理缓存",
//         description: "运行缓存清理扫描以释放空间",
//         action: "navigate_to",
//         target: "cleanup",
//         confidence: 90,
//       },
//     ],
//     "storage/low": [
//       {
//         title: "查看大文件",
//         description: "扫描并管理占用空间的大文件",
//         action: "navigate_to",
//         target: "largefiles",
//         confidence: 88,
//       },
//       {
//         title: "清理重复文件",
//         description: "查找并清理重复的文件",
//         action: "navigate_to",
//         target: "duplicates",
//         confidence: 82,
//       },
//     ],
//   };
//
//   return suggestionsMap[analysisType] || [
//     {
//       title: "运行系统扫描",
//       description: "执行完整系统扫描获取详细分析",
//       action: "run_scan",
//       target: "full_system",
//       confidence: 65,
//     },
//   ];
// }

/** macOS 完全磁盘访问权限状态（其他平台恒为 granted）。 */
export interface FdaStatus {
  status: number;
  granted: boolean;
  detail: string;
  isMacOS: boolean;
  categories: { id: string; needsFDA: boolean; available: boolean; reason: string }[];
}

export async function fetchFdaStatus(): Promise<FdaStatus> {
  const dto = (await SettingsService.FDAStatus()) as unknown as FdaStatus;
  return { ...dto, categories: dto.categories ?? [] };
}

/** 打开 macOS 设置 → 隐私 → 完全磁盘访问。 */
export async function openPrivacySettings(): Promise<string> {
  return (await SettingsService.OpenPrivacySettings()) as unknown as string;
}

/** 会话归档预览（只读）：列出保留策略判定将归档的会话。 */
export async function fetchArchivePreview() {
  return TaskService.ArchivePreview();
}

/** 归档指定会话到冷目录（只复制+校验，原件删除仍走 Clean 管线）。 */
export async function archiveSessions(paths: string[]) {
  return TaskService.ArchiveSessions(paths);
}

/** 会话同步配置（口令只回是否已设置）。 */
export async function fetchSessionSyncConfig() {
  return TaskService.GetSessionSyncConfig();
}

/** 保存会话同步配置；passphrase 为空表示沿用已有口令。 */
export async function saveSessionSyncConfig(target: string, passphrase: string) {
  return TaskService.SaveSessionSyncConfig(target, passphrase);
}

/** 会话同步状态：配置 + 本机/远端会话概况。 */
export async function fetchSessionSyncStatus() {
  return TaskService.SessionSyncStatus();
}

/** 推送本机会话到同步目录（增量，加密）。 */
export async function sessionSyncPush() {
  return TaskService.SessionSyncPush();
}

/** 从同步目录拉取本机没有的会话（只补缺，不覆盖）。 */
export async function sessionSyncPull() {
  return TaskService.SessionSyncPull();
}


/** 扫描趋势：7/30 天增长榜 + APFS 本地快照提示（只读，默认关）。 */
export async function fetchScanTrend() {
  return TaskService.ScanTrend();
}

/** 卸载残留清单（默认关、只列不清、全部默认不勾）。 */
/** 一条卸载残留（对齐 Go ResidueDTO）。risk: confirm=低风险 / review=需复核 / audit=仅审计不可清理。 */
export interface AppResidue {
  path: string;
  bundle?: string;
  bundleId?: string;
  risk: "confirm" | "review" | "audit";
  selectable: boolean;
}

export async function fetchResidues(): Promise<AppResidue[]> {
  return ((await TaskService.ListResidues()) ?? []) as unknown as AppResidue[];
}

/** 清理用户勾选的卸载残留：一律进回收站、可撤销，返回卸载同款结果。 */
export async function cleanResidues(paths: string[]): Promise<UninstallResult> {
  return (await UninstallService.CleanResidues(paths)) as unknown as UninstallResult;
}

/** 清理前复查残留项是否已被重装；true 表示必须中止。 */
export async function residueReinstallGuard(paths: string[]) {
  return TaskService.ResidueReinstallGuard(paths) as unknown as Promise<boolean>;
}

/** 崩溃恢复：列出上次中断、尚未确认恢复的清理（只读）。 */
export async function fetchPendingCleans() {
  return (await TaskService.PendingCleans()) ?? [];
}

/** 崩溃恢复：撤销中断清理中已移入回收站的项，返回恢复汇总。 */
export async function recoverPendingCleans() {
  return TaskService.RecoverPending();
}

/** 进程与端口诊断（只读）：僵尸进程 + 开发端口占用。 */
export async function fetchProcessDiagnostics() {
  return TaskService.ProcessDiagnostics();
}

/** 终止占用白名单端口的进程；confirm 必须为 true（前端二次确认）。 */
export async function terminatePortProcess(pid: number, port: number, confirm: boolean) {
  return TaskService.TerminatePortProcess(pid, port, confirm);
}

/** 系统项提权执行：只传 ruleID，后端查规则库白名单；confirm 必须为 true。 */
export async function runElevatedGuide(ruleId: string, confirm: boolean) {
  return TaskService.RunElevatedGuide(ruleId, confirm);
}

/* ── 进程管理（ProcessService，系统维护模块）───────────────────────────────── */

import {
  ProcessService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";

/** 前端侧进程清单项类型（对齐 Go ProcessDTO）。 */
export interface ProcessInfo {
  pid: number;
  ppid: number;
  name: string;
  command: string;
  cpu: number;
  rssBytes: number;
  startTime: string;
  user: string;
  ports: number[] | null;
  appName?: string;
  iconDataUrl?: string;
  agentId?: string;
  agent?: string;
}

/** 进程清单响应；denied=true 表示 sysmaintProcess 未启用。 */
export interface ProcessList {
  denied: boolean;
  current: string;
  items: ProcessInfo[];
  error?: string;
  page: number;
  pageSize: number;
  total: number;
  pages: number;
}

/** 结束进程结果；needsConfirm=true 时带 agentId/agent 弹二次确认。 */
export interface KillOutcome {
  outcome: string;
  message: string;
  needsConfirm: boolean;
  agentId?: string;
  agent?: string;
}

/** 拉取进程清单（按 CPU 降序；sysmaintProcess 关闭时 denied=true）。 */
export async function fetchProcesses(page = 1, pageSize = 25, query = ""): Promise<ProcessList> {
  const dto = (await ProcessService.List(page, pageSize, query)) as unknown as ProcessList;
  return { ...dto, items: dto.items ?? [] };
}

/**
 * 结束进程。agent 进程首次调用返回 needsConfirm=true（不实际执行），
 * 用户确认后带 force=true 重试。
 */
export async function killProcess(pid: number, force: boolean): Promise<KillOutcome> {
  return (await ProcessService.Kill(pid, force)) as unknown as KillOutcome;
}

/* ── 开机启动项（StartupService，系统维护模块）─────────────────────────────── */

import {
  StartupService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";

/** 前端侧启动项类型（对齐 Go StartupItemDTO）。 */
export interface StartupItem {
  label: string;
  path: string;
  program: string;
  runAtLoad: boolean;
  loaded: boolean;
  disabled: boolean;
  source: "user" | "system";
  canToggle: boolean;
  unknown: boolean;
  appleSystem: boolean;
  iconDataUrl?: string;
  arguments?: string;
  kind: string;
}

/** 启动项清单响应；denied=true 表示 sysmaintStartup 未启用。 */
export interface StartupList {
  denied: boolean;
  supported?: boolean;
  platform?: string;
  message?: string;
  items: StartupItem[];
}

/** 拉取启动项清单（sysmaintStartup 关闭时 denied=true）。 */
export async function fetchStartupItems(): Promise<StartupList> {
  const dto = (await StartupService.List()) as unknown as StartupList;
  return { ...dto, items: dto.items ?? [] };
}

/** 禁用/启用一个启动项（enable=false 禁用）；仅清单内且 canToggle 的项可操作。 */
export async function toggleStartupItem(label: string, enable: boolean): Promise<{ outcome: string; message: string }> {
  return (await StartupService.Toggle(label, enable)) as unknown as { outcome: string; message: string };
}

/** 单条启动项的 AI/规则分析（后端只发元数据，不含路径、命令或参数）。 */
export interface StartupAIItem {
  function: string;
  enableEffect: string;
  disableEffect: string;
  bootImpact: string;
  advice: string;
  source: "ai" | "rule";
  status: "ok" | "fallback";
  message?: string;
}

/** 整表启动项的定性分析。 */
export interface StartupAIOverview {
  text: string;
  source: "ai" | "rule";
  status: "ok" | "fallback";
  message?: string;
}

/** 分析单个启动项：作用、开关影响、启动耗时定性判断与建议。 */
export async function explainStartupItem(label: string): Promise<StartupAIItem> {
  return (await StartupService.ExplainItem(label)) as unknown as StartupAIItem;
}

/** 分析整份启动项清单，给出启动负担构成与一条总体建议。 */
export async function explainStartupOverview(): Promise<StartupAIOverview> {
  return (await StartupService.ExplainOverview()) as unknown as StartupAIOverview;
}

/* ── 应用卸载（UninstallService，系统维护模块）─────────────────────────────── */

import {
  UninstallService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";

/** 前端侧已安装应用类型（对齐 Go AppDTO）。 */
export interface InstalledApp {
  name: string;
  path: string;
  bundleId: string;
  version: string;
  installedAt?: string;
  lastUsedAt?: string;
  sizeBytes?: number;
  iconDataUrl?: string;
  detailsPending?: boolean;
  running: boolean;
  runningKnown: boolean;
  protected: boolean;
  metadataError?: string;
  installSource?: string;
  publisher?: string;
  installLocation?: string;
  description?: string;
  /** 简介来源：curated（内置中文库）/ plist（应用自带）/ upstream（上游英文）/ empty。 */
  descriptionSource?: "curated" | "plist" | "upstream" | "empty" | string;
  /** 命中的上游记录标识（cask token / winget 包 ID），空表示未命中。 */
  catalogMatch?: string;
  uninstallGuide?: string[];
  canUninstall: boolean;
  uninstallMode: string;
  registryKey?: string;
  leftovers: AppLeftover[];
  /** shell / hook / MCP 配置中的文本引用，只提示不修改。 */
  configRefs?: { file: string; line: number; kind: string }[];
  /** 可能属于该应用的开机启动项，卸载前可先禁用。 */
  startupRefs?: { label: string; path: string; program: string; disabled: boolean }[];
}

/** 应用残留。 */
export interface AppLeftover {
  path: string;
  location: string;
  kind: string; // bundle | name | group | catalog（上游软件信息库声明）
  confidence?: string;
  reason?: string;
  /** 确认页是否默认勾选：上游声明的路径默认不勾选，需用户显式选择。 */
  autoSelect: boolean;
}

/** 应用清单响应；denied=true 表示 sysmaintUninstall 未启用。 */
export interface AppList {
  denied: boolean;
  supported: boolean;
  platform: string;
  error?: string;
  apps: InstalledApp[];
}

/** 卸载逐项结果。 */
export interface UninstallItem {
  path: string;
  name?: string;
  status: "deleted" | "skipped" | "failed";
  note?: string;
}

/** 卸载结果（对齐 Go UninstallResultDTO）。 */
export interface UninstallResult {
  taskId: string;
  deletedCount: number;
  skippedCount: number;
  failedCount: number;
  reclaimed: number;
  undoable: boolean;
  items: UninstallItem[];
}

export interface OfficialUninstallResult {
  taskId: string;
  status: "started" | "completed" | "failed" | "unsupported";
  exitCode: number;
  note?: string;
  startedAt: string;
}

/** 拉取已安装应用清单（含预发现残留；sysmaintUninstall 关闭时 denied=true）。 */
export async function fetchInstalledApps(): Promise<AppList> {
  const dto = (await UninstallService.List()) as unknown as AppList;
  return { ...dto, apps: (dto.apps ?? []).map((a) => ({ ...a, leftovers: a.leftovers ?? [] })) };
}

export async function fetchCachedInstalledApps(): Promise<AppList> {
  const dto = (await UninstallService.CachedList()) as unknown as AppList;
  return { ...dto, apps: (dto.apps ?? []).map((a) => ({ ...a, leftovers: a.leftovers ?? [] })) };
}

/** 启动后台卸载扫描；结果通过 sysmaint:uninstall:* 事件流返回。 */
export async function startUninstallScan(): Promise<string> {
  return UninstallService.StartScan() as unknown as Promise<string>;
}

/** 取消后台卸载扫描。 */
export async function cancelUninstallScan(): Promise<boolean> {
  return UninstallService.CancelScan() as unknown as Promise<boolean>;
}

/** 按需统计应用/残留大小（前端点击时才取，避免清单阶段全量磁盘遍历）。 */
export async function appSize(path: string): Promise<number> {
  return UninstallService.Size(path) as unknown as Promise<number>;
}

/** 卸载应用：本体 + 勾选残留进回收站；运行中/受保护/清单外一律被后端拒绝。 */
export async function uninstallApp(appPath: string, leftoverPaths: string[]): Promise<UninstallResult> {
  const dto = (await UninstallService.Uninstall(appPath, leftoverPaths)) as unknown as UninstallResult;
  return { ...dto, items: dto.items ?? [] };
}

/** 执行后端固定的官方卸载入口，前端不能传入命令或参数。 */
export async function executeOfficialUninstall(appPath: string): Promise<OfficialUninstallResult> {
  return UninstallService.ExecuteOfficialUninstall(appPath, true) as unknown as Promise<OfficialUninstallResult>;
}

/** 从回收站还原一次卸载。 */
export async function undoUninstall(taskId: string): Promise<boolean> {
  return UninstallService.Undo(taskId) as unknown as Promise<boolean>;
}

/** 将应用标记为“始终忽略”，后续残留扫描自动跳过。 */
export async function ignoreOrphan(bundleId: string): Promise<boolean> {
  return UninstallService.IgnoreOrphan(bundleId) as unknown as Promise<boolean>;
}

/* ── 系统瘦身（SlimService，系统维护模块，仅 Windows）──────────────────────── */

import {
  SlimService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";

/** 前端侧瘦身条目（对齐 Go SlimItemDTO）。 */
export interface SlimItem {
  id: string; // hibernation | pagefile | winsxs | wsl2vhdx
  name: string;
  description: string;
  warning: string;
  sizeBytes?: number;
  statusText: string;
  guide: string; // 官方命令原文，只复制不执行
  analyzing: boolean;
  /** 发现的虚拟磁盘清单（仅 wsl2vhdx 条目）。 */
  vhds?: SlimVHDDisk[];
}

/** 一块虚拟磁盘（路径 + 宿主机文件占用）。 */
export interface SlimVHDDisk {
  path: string;
  sizeBytes: number;
}

/** 瘦身清单响应；denied=true 表示 sysmaintSlim 未启用。 */
export interface SlimList {
  denied: boolean;
  items: SlimItem[];
}

/** WinSxS 分析结果（事件 sysmaint:winsxs-ready 载荷同形）。 */
export interface SlimWinSxS {
  ok: boolean;
  statusText: string;
  sizeBytes?: number;
}

/** 拉取瘦身条目（winsxs 分析中时 analyzing=true，结果经事件补推）。 */
export async function fetchSlimItems(): Promise<SlimList> {
  const dto = (await SlimService.List()) as unknown as SlimList;
  return { ...dto, items: dto.items ?? [] };
}

/** 显式触发一次 WinSxS 分析（结果经事件推送）。 */
export async function analyzeWinSxS(): Promise<SlimWinSxS> {
  return SlimService.AnalyzeWinSxS() as unknown as Promise<SlimWinSxS>;
}

/** 中断进行中的 WinSxS 只读分析（杀掉 DISM 分析进程），不更新结果。 */
export async function cancelSlimAnalyze(): Promise<boolean> {
  return SlimService.CancelWinSxSAnalyze() as unknown as Promise<boolean>;
}

/* ── 注册表清理（RegistryService，系统维护模块，仅 Windows）────────────────── */

import {
  RegistryService,
  ContextMenuService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";

/** 前端侧注册表残留条目（对齐 Go RegistryEntryDTO）。 */
export interface RegistryEntry {
  path: string;
  name: string;
  associatedPath: string;
  issue: string;
  relatedPaths?: string[];
}

/** 扫描响应；denied=true 表示 sysmaintRegistry 未启用。 */
export interface RegistryScan {
  denied: boolean;
  cancelled?: boolean;
  entries: RegistryEntry[];
  truncated: boolean;
  totalCount: number;
}

/** 删除结果；backupReg 是 .reg 备份文件路径（双击可导入恢复）。 */
export interface RegistryDelete {
  ok: boolean;
  backupReg?: string;
  message?: string;
}

/** 只读扫描 HKCR\Applications 文件关联残留（铁证四条件全过才输出）。 */
export async function scanRegistry(): Promise<RegistryScan> {
  const dto = (await RegistryService.Scan()) as unknown as RegistryScan;
  return { ...dto, entries: dto.entries ?? [] };
}

/** 中断进行中的注册表扫描。 */
export async function cancelRegistryScan(): Promise<boolean> {
  return RegistryService.CancelScan() as unknown as Promise<boolean>;
}

/** 删除勾选条目：备份先行（失败整批拒绝），.reg 备份登记台账。 */
export async function deleteRegistryEntries(names: string[]): Promise<RegistryDelete> {
  return RegistryService.Delete(names) as unknown as Promise<RegistryDelete>;
}

/* ── 右键菜单清理（ContextMenuService，系统维护模块，仅 Windows）────────────── */

export interface ContextMenuEntry {
  id: string;
  displayName: string;
  keyName: string;
  registryPath: string;
  regRoot: string;
  regSubpath: string;
  scope: string;
  iconPath?: string;
  command?: string;
  exePath?: string;
  exeStatus: "ok" | "missing" | "unknown";
  needsAdmin: boolean;
  isSystemProtected: boolean;
  riskLevel: string;
}

export interface ContextMenuScan {
  denied: boolean;
  cancelled?: boolean;
  entries: ContextMenuEntry[];
  invalidCount: number;
  scanDurationMs: number;
}

export interface ContextMenuDelete {
  deletedCount: number;
  failedCount: number;
  details: { id: string; success: boolean; error?: string }[];
  backupReg?: string;
  message?: string;
}

/** 只读扫描右键菜单条目；denied=true 表示 sysmaintContextMenu 未启用。 */
export async function scanContextMenus(): Promise<ContextMenuScan> {
  const dto = (await ContextMenuService.Scan()) as unknown as ContextMenuScan;
  return { ...dto, entries: dto.entries ?? [] };
}

/** 中断进行中的右键菜单扫描。 */
export async function cancelContextMenuScan(): Promise<boolean> {
  return ContextMenuService.CancelScan() as unknown as Promise<boolean>;
}

/** 删除勾选条目：备份先行 + 现查复判。 */
export async function deleteContextMenuEntries(entries: { id: string; regRoot: string; regSubpath: string }[]): Promise<ContextMenuDelete> {
  return ContextMenuService.Delete(entries) as unknown as Promise<ContextMenuDelete>;
}

/** 打开 .reg 备份目录；返回空串成功，否则错误信息。 */
export async function openContextMenuBackupDir(): Promise<string> {
  return ContextMenuService.OpenBackupDir() as unknown as Promise<string>;
}

/* ── 大文件清理与重复文件清理（LargeFilesService / DuplicatesService，系统维护模块）── */

import {
  LargeFilesService,
  DuplicatesService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";

/** 前端侧大文件条目（对齐 Go LargeFileEntryDTO）。 */
export interface LargeFileEntry {
  name: string;
  path: string;
  parentPath: string;
  size: number;
  modified: string;
}

/** 大文件扫描结果；denied 未启用时服务返回空对象，这里以字段缺失兜底。 */
export interface LargeFilesResult {
  taskId: string;
  roots: string[];
  scannedAt: string;
  minBytes: number;
  totalBytes: number;
  totalCount: number;
  returnedCount: number;
  truncated: boolean;
  /** 遍历期达到文件数上限，结果不完整（与「仅显示前 2000 项」不同）。 */
  scanTruncated?: boolean;
  skippedCount: number;
  entries: LargeFileEntry[];
}

/** 扫描/删除共用进度与错误载荷（对齐 Go FileCleanProgressDTO）。 */
export interface FileCleanProgress {
  taskId: string;
  stage: string; // analyzing | validating | hashing
  currentPath?: string;
  filesScanned: number;
  bytesScanned: number;
  foundItems?: number;
  foundBytes?: number;
  hashedFiles?: number;
  elapsedMs: number;
  error?: string;
}

/** 逐项删除结果。 */
export interface FileCleanItem {
  path: string;
  name?: string;
  status: "deleted" | "skipped" | "failed";
  note?: string;
}

/** 批量删除结果（文件已进系统回收站，可撤销）。 */
export interface FileCleanResult {
  taskId: string;
  deletedCount: number;
  skippedCount: number;
  failedCount: number;
  reclaimed: number;
  undoable: boolean;
  items: FileCleanItem[];
}

/** 重复副本条目；policy=protected 的成员不可勾选删除。 */
export interface DupEntry {
  path: string;
  name: string;
  parentPath: string;
  size: number;
  modified: string;
  policy: "cleanable" | "protected";
}

/** 内容相同的一组文件。 */
export interface DupGroup {
  id: string;
  sha256: string;
  bytesPerFile: number;
  reclaimBytes: number;
  sharedHint: string;
  note?: string;
  members: DupEntry[];
}

/** 重复扫描结果（首页随 done 事件下发，余量走 getDuplicateGroups）。 */
export interface DuplicatesResult {
  taskId: string;
  locations: string[];
  minBytes: number;
  scannedAt: string;
  filesScanned: number;
  skippedCount: number;
  degraded: boolean;
  totalReclaim: number;
  groupCount: number;
  groups: DupGroup[];
}

/** GetGroups 的一页。 */
export interface DupGroupsPage {
  taskId: string;
  offset: number;
  total: number;
  groups: DupGroup[];
}

/** 打开原生目录选择器，返回所选目录（取消为空串）。 */
export async function selectScanFolder(kind: "largefiles" | "dupes"): Promise<string> {
  if (kind === "largefiles") return LargeFilesService.SelectFolder();
  return DuplicatesService.SelectFolder();
}

/** 打开原生目录选择器（通用，供深度扫描页选扫描范围），返回所选目录（取消为空串）。 */
export async function selectFolder(): Promise<string> {
  return LargeFilesService.SelectFolder();
}

/** 后台扫描大文件，返回任务 ID；mode=quick 走 Spotlight，其余走完整遍历。 */
export async function scanLargeFiles(roots: string[], minMB: number, mode: "quick" | "full" = "full"): Promise<string> {
  return LargeFilesService.Scan(roots, minMB, mode);
}

/** 按新阈值内存重过滤（不重扫）。 */
export async function filterLargeFiles(scanId: string, minMB: number): Promise<LargeFilesResult> {
  const dto = (await LargeFilesService.Filter(scanId, minMB)) as unknown as LargeFilesResult;
  return { ...dto, roots: dto.roots ?? [], entries: dto.entries ?? [] };
}

/** 取消当前大文件扫描。 */
export async function cancelLargeFiles(): Promise<boolean> {
  return LargeFilesService.Cancel();
}

/** 删除选中的大文件（进系统回收站，可撤销）。 */
export async function deleteLargeFiles(scanId: string, paths: string[]): Promise<FileCleanResult> {
  const dto = (await LargeFilesService.Delete(scanId, paths)) as unknown as FileCleanResult;
  return { ...dto, items: dto.items ?? [] };
}

/** 从回收站还原一次大文件删除。 */
export async function undoLargeFiles(taskId: string): Promise<boolean> {
  return LargeFilesService.Undo(taskId);
}

/** 后台检测重复文件，返回任务 ID；首页经 sysmaint:duplicates:done 下发。 */
export async function scanDuplicates(locations: string[], minKB: number): Promise<string> {
  return DuplicatesService.Scan(locations, minKB);
}

/** 分页拉取重复分组。 */
export async function getDuplicateGroups(scanId: string, offset: number, limit: number): Promise<DupGroupsPage> {
  const dto = (await DuplicatesService.GetGroups(scanId, offset, limit)) as unknown as DupGroupsPage;
  return { ...dto, groups: dto.groups ?? [] };
}

/** 取消当前重复扫描。 */
export async function cancelDuplicates(): Promise<boolean> {
  return DuplicatesService.Cancel();
}

/** 删除选中的副本（服务端强制每组至少保留一个；进回收站）。 */
export async function deleteDuplicates(scanId: string, paths: string[]): Promise<FileCleanResult> {
  const dto = (await DuplicatesService.Delete(scanId, paths)) as unknown as FileCleanResult;
  return { ...dto, items: dto.items ?? [] };
}

/** 从回收站还原一次副本删除。 */
export async function undoDuplicates(taskId: string): Promise<boolean> {
  return DuplicatesService.Undo(taskId);
}

/* ── 磁盘空间分析（DiskAnalysisService，系统维护模块）─────────────────────── */

import {
  DiskAnalysisService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";

/** 可分析的存储卷（对齐 Go DiskVolumeDTO）。 */
export interface DiskVolume {
  name: string;
  mountPoint: string;
  totalBytes: number;
  availableBytes: number;
  usedBytes: number;
}

export interface DiskVolumeList {
  denied: boolean;
  volumes: DiskVolume[];
}

/** 标准文件夹与最近分析过的根路径（范围选择下拉的数据源）。 */
export interface DiskFolders {
  denied: boolean;
  home: string;
  folders: string[];
  recent: string[];
}

/** 扫描覆盖缺口（跳过一律计数，不静默丢弃）。 */
export interface DiskCoverage {
  permissionDenied: number;
  readErrors: number;
  linkOrMount: number;
}

/** 扫描结束事件载荷（对齐 Go DiskScanDoneDTO）；结果本体经 fetchDiskResult 拉取。 */
export interface DiskScanDone {
  taskId: string;
  scanId: string;
  root: string;
  cancelled: boolean;
  error?: string;
  totalBytes: number;
  totalEntryCount: number;
  skippedCount: number;
  coverage: DiskCoverage;
}

/** 当前目录下一条可见条目。 */
export interface DiskEntry {
  name: string;
  path: string;
  bytes: number;
  fileCount: number;
  isDir: boolean;
  modifiedAt: number; // unix 毫秒
}

/** 层级树节点（treemap 数据源）。 */
export interface DiskDirNode {
  name: string;
  path: string;
  bytes: number;
  fileCount: number;
  children: DiskDirNode[];
}

/** 一次扫描的结果（可见条目 + 层级树）；denied/error 需先判空。 */
export interface DiskAnalysisResult {
  denied: boolean;
  error?: string;
  scanId: string;
  root: string;
  scannedAt: string;
  totalBytes: number;
  totalEntryCount: number;
  skippedCount: number;
  coverage: DiskCoverage;
  entries: DiskEntry[];
  remainderCount: number;
  directoryHierarchy: DiskDirNode | null;
}

export interface DiskRemainderPage {
  denied: boolean;
  error?: string;
  entries: DiskEntry[];
  total: number;
}

/** 快照元数据（空间变化页的对比对象）。 */
export interface DiskSnapshotMeta {
  id: string;
  root: string;
  scannedAt: string;
  totalBytes: number;
  totalEntryCount: number;
  truncated: boolean;
}

export interface DiskSnapshotList {
  denied: boolean;
  root: string;
  error?: string;
  snapshots: DiskSnapshotMeta[];
}

/** 一条目录级差异。 */
export interface DiskDirDelta {
  path: string;
  bytesA: number;
  bytesB: number;
  deltaBytes: number;
  filesA: number;
  filesB: number;
  added: boolean;
  removed: boolean;
}

/** 两次快照的对比结果。 */
export interface DiskDiff {
  denied: boolean;
  error?: string;
  root: string;
  scannedAtA: string;
  scannedAtB: string;
  totalBytesA: number;
  totalBytesB: number;
  totalDeltaBytes: number;
  changedCount: number;
  addedCount: number;
  removedCount: number;
  truncated: boolean;
  dirs: DiskDirDelta[];
}

/** 可分析卷列表（sysmaintDisk 关闭时 denied=true）。 */
export async function fetchDiskVolumes(): Promise<DiskVolumeList> {
  const dto = (await DiskAnalysisService.Volumes()) as unknown as DiskVolumeList;
  return { ...dto, volumes: dto.volumes ?? [] };
}

/** 标准文件夹 + 最近分析根路径。 */
export async function fetchDiskFolders(): Promise<DiskFolders> {
  const dto = (await DiskAnalysisService.StandardFolders()) as unknown as DiskFolders;
  return { ...dto, folders: dto.folders ?? [], recent: dto.recent ?? [] };
}

/** 打开原生目录选择器（取消返回空串）。 */
export async function selectDiskFolder(): Promise<string> {
  return DiskAnalysisService.SelectFolder();
}

/** 后台扫描 root，返回任务 ID；进度/结束经 sysmaint:diskanalysis:* 事件下发。 */
export async function startDiskScan(root: string): Promise<string> {
  return DiskAnalysisService.StartScan(root) as unknown as Promise<string>;
}

/** 取消当前扫描（只读扫描，取消不删不改）。 */
export async function cancelDiskScan(): Promise<boolean> {
  return DiskAnalysisService.CancelScan() as unknown as Promise<boolean>;
}

/** 拉取扫描结果（可见条目 + 层级树；余量走 fetchDiskRemainder）。 */
export async function fetchDiskResult(scanId: string): Promise<DiskAnalysisResult> {
  const dto = (await DiskAnalysisService.Result(scanId)) as unknown as DiskAnalysisResult;
  return { ...dto, entries: dto.entries ?? [] };
}

/** 余量分页（可见条目之外的隐藏条目）。 */
export async function fetchDiskRemainder(scanId: string, offset: number, limit: number): Promise<DiskRemainderPage> {
  const dto = (await DiskAnalysisService.Remainder(scanId, offset, limit)) as unknown as DiskRemainderPage;
  return { ...dto, entries: dto.entries ?? [] };
}

/** 逐层展开结果（只覆盖直接子项）。quickPath=true 表示来自系统索引，体积可能偏小。 */
export interface DiskShallowResult {
  denied: boolean;
  root: string;
  mode: string;
  scannedAt: string;
  entries: DiskEntry[];
  totalBytes: number;
  quickPath: boolean;
  coverage?: { permissionDenied: number; readErrors: number; linkOrMount: number };
}

/**
 * 逐层展开 dir 的直接子项。mode="quick" 走系统索引（仅 macOS），
 * 不可用时后端返回错误，调用方应回退 "shallow"。
 */
export async function scanDiskShallow(dir: string, mode: "quick" | "shallow"): Promise<DiskShallowResult> {
  const dto = (await DiskAnalysisService.ScanShallow(dir, mode)) as unknown as DiskShallowResult;
  return { ...dto, entries: dto.entries ?? [] };
}

/** 某根路径的快照列表（新→旧）。 */
export async function fetchDiskSnapshots(root: string): Promise<DiskSnapshotList> {
  const dto = (await DiskAnalysisService.Snapshots(root)) as unknown as DiskSnapshotList;
  return { ...dto, snapshots: dto.snapshots ?? [] };
}

/** 对比两份快照（a 为基线，b 为当前）。 */
export async function fetchDiskDiff(root: string, idA: string, idB: string): Promise<DiskDiff> {
  const dto = (await DiskAnalysisService.Diff(root, idA, idB)) as unknown as DiskDiff;
  return { ...dto, dirs: dto.dirs ?? [] };
}

/** 在访达中显示条目（只读操作；返回错误信息，空串为成功）。 */
export async function revealDiskEntry(path: string): Promise<string> {
  return DiskAnalysisService.Reveal(path) as unknown as Promise<string>;
}

/** 把分析条目移入回收站（会话内校验 + safety 拦截；可撤销）。 */
export async function deleteDiskEntries(scanId: string, paths: string[]): Promise<FileCleanResult> {
  const dto = (await DiskAnalysisService.Delete(scanId, paths)) as unknown as FileCleanResult;
  return { ...dto, items: dto.items ?? [] };
}

/** 从回收站还原一次磁盘分析删除。 */
export async function undoDiskDelete(taskId: string): Promise<boolean> {
  return DiskAnalysisService.Undo(taskId) as unknown as Promise<boolean>;
}

/* ── 应用更新（AppUpdatesService）──────────────────────────────────────────── */

import { AppUpdatesService } from "../../bindings/github.com/HanoCode/CachePal/internal/services";

/** 一条应用更新状态（对齐 Go AppUpdateDTO）。 */
export interface AppUpdateInfo {
  id: string;
  source: string;
  current: string;
  latest: string;
  state: string;
  reason: string;
  notesUrl: string;
  action: string;
}

/** 一次更新动作的结果（对齐 Go AppUpgradeResultDTO）。 */
export interface AppUpgradeResult {
  id: string;
  done: boolean;
  version: string;
  code: string;
  detail: string;
  command: string;
}

export interface AppUpdateProgress {
  taskId: string;
  phase: string;
  done: number;
  total: number;
  current: string;
  error?: string;
}

/** 当前平台是否支持应用更新（macOS 支持）。 */
export async function appUpdatesSupported(): Promise<boolean> {
  return AppUpdatesService.Supported() as unknown as Promise<boolean>;
}

/** 上一次完成的检查结果，用于快速首屏。 */
export async function cachedAppUpdates(): Promise<AppUpdateInfo[]> {
  return (await AppUpdatesService.CachedUpdates()) ?? [];
}

/** 扫描已安装应用并检查更新；结果经 appmgr:updates:* 事件推送。 */
export async function startAppUpdateScan(): Promise<string> {
  return AppUpdatesService.StartScan() as unknown as Promise<string>;
}

/** 取消当前更新检查。 */
export async function cancelAppUpdateScan(): Promise<boolean> {
  return AppUpdatesService.CancelScan() as unknown as Promise<boolean>;
}

/** 更新应用；只传应用 ID，命令由后端在检查时固定。 */
export async function upgradeApp(id: string): Promise<AppUpgradeResult> {
  return AppUpdatesService.Upgrade(id) as unknown as Promise<AppUpgradeResult>;
}

// ---- 会话隔离区（vibe-coding 设计 §2.1）：发现/聚合/确认清单/隔离/恢复/清除 ----

export type {
  QuarantineConfirmDTO,
  QuarantineExecuteDTO,
  QuarantineGroupDTO,
  QuarantineItemDTO,
  QuarantineListDTO,
  QuarantineOpDTO,
  QuarantinePlanDTO,
  QuarantinePreviewDTO,
  QuarantineSessionDTO,
};
export type {
  PrivacyConfirmDTO,
  PrivacyExecuteDTO,
  PrivacyItemDTO,
  PrivacyPermissionDTO,
  PrivacyPlanDTO,
  PrivacyScanDTO,
  PrivacyUndoDTO,
};

/** 只读发现会话并聚合；prefixLen=0 只按项目分组。 */
export async function fetchQuarantinePreview(prefixLen = 0): Promise<QuarantinePreviewDTO> {
  return (await QuarantineService.Preview(prefixLen)) as QuarantinePreviewDTO;
}

/** 生成结构化清单（不移动任何文件）；retentionDays<=0 用默认 30 天。 */
export async function prepareQuarantine(retentionDays = 0): Promise<QuarantinePlanDTO> {
  return (await QuarantineService.Prepare(retentionDays)) as QuarantinePlanDTO;
}

/** 对清单中勾选的会话显式确认，拿到绑定 digest 与过期时间的 token。 */
export async function confirmQuarantine(planId: string, sessionIds: string[]): Promise<QuarantineConfirmDTO> {
  return (await QuarantineService.Confirm(planId, sessionIds)) as QuarantineConfirmDTO;
}

/** 只在有效确认下移动会话；digest 不符/过期整体拒绝。 */
export async function executeQuarantine(c: QuarantineConfirmDTO): Promise<QuarantineExecuteDTO> {
  return (await QuarantineService.Execute(c)) as QuarantineExecuteDTO;
}

/** 列出隔离区全部条目（含已恢复/已清除的审计记录）。 */
export async function fetchQuarantineList(): Promise<QuarantineListDTO> {
  return (await QuarantineService.List()) as QuarantineListDTO;
}

/** 恢复条目：后端校验 sha256 后移回原路径，冲突不覆盖。 */
export async function restoreQuarantine(entryId: string): Promise<QuarantineOpDTO> {
  return (await QuarantineService.Restore(entryId)) as QuarantineOpDTO;
}

/** 清除条目：mode=trash（默认，进回收站）或 permanent（需显式确认）。 */
export async function purgeQuarantine(
  entryId: string,
  mode: "trash" | "permanent",
  permanentConfirm: boolean,
  force: boolean,
): Promise<QuarantineOpDTO> {
  return (await QuarantineService.Purge(entryId, mode, permanentConfirm, force)) as QuarantineOpDTO;
}

// ---- 隐私清理（vibe-coding 设计 §2.5）：扫描/清单/二次确认/回收站/撤销 ----

export async function scanPrivacy(): Promise<PrivacyScanDTO> {
  return (await PrivacyService.Scan()) as PrivacyScanDTO;
}

/** 中断进行中的隐私扫描。 */
export async function cancelPrivacyScan(): Promise<boolean> {
  return PrivacyService.CancelScan() as unknown as Promise<boolean>;
}

export async function preparePrivacy(scanId: string, ids: string[]): Promise<PrivacyPlanDTO> {
  return (await PrivacyService.Prepare(scanId, ids)) as PrivacyPlanDTO;
}

export async function confirmPrivacy(
  planId: string,
  itemIds: string[],
  secondConfirm: boolean,
): Promise<PrivacyConfirmDTO> {
  return (await PrivacyService.Confirm(planId, itemIds, secondConfirm)) as PrivacyConfirmDTO;
}

export async function executePrivacy(c: PrivacyConfirmDTO): Promise<PrivacyExecuteDTO> {
  return (await PrivacyService.Execute(c)) as PrivacyExecuteDTO;
}

export async function undoPrivacy(taskId: string): Promise<PrivacyUndoDTO> {
  return (await PrivacyService.Undo(taskId)) as PrivacyUndoDTO;
}

/* ── 自定义清理（规则持久化 + 按业务适配的扫描入口）────────────────────── */

export type { CustomCleanupPreferencesDTO, CustomCleanupRuleDTO, CustomScanPrepareDTO };

export async function loadCustomCleanupRules(): Promise<CustomCleanupPreferencesDTO> {
  return CustomCleanupService.LoadPreferences();
}

export async function saveCustomCleanupRules(prefs: CustomCleanupPreferencesDTO): Promise<void> {
  await CustomCleanupService.SavePreferences(prefs);
}

/** 校验规则并扫描出权威文件范围，返回 scanID；后续清理只能按 scanID 解析。 */
export async function prepareCustomScan(prefs: CustomCleanupPreferencesDTO): Promise<CustomScanPrepareDTO> {
  return CustomCleanupService.PrepareScan(prefs);
}

export async function scanCustomLargeFiles(scanId: string, prefs: CustomCleanupPreferencesDTO, minMB: number): Promise<string> {
  return LargeFilesService.ScanCustom(scanId, prefs, minMB);
}

export async function scanCustomDuplicates(scanId: string, prefs: CustomCleanupPreferencesDTO, minKB: number): Promise<string> {
  return DuplicatesService.ScanCustom(scanId, prefs, minKB);
}

export async function scanCustomDeepClean(scanId: string, prefs: CustomCleanupPreferencesDTO): Promise<ScanSummary> {
  const dto = await TaskService.ScanCustom(scanId, prefs);
  return toScanSummary(dto);
}

export async function projectsReportCustom(
  scanId: string,
  prefs: CustomCleanupPreferencesDTO,
  minMB: number,
): Promise<unknown> {
  return WorkbenchService.ProjectsReportCustom(scanId, prefs, minMB);
}

export async function startCustomDiskScan(scanId: string, prefs: CustomCleanupPreferencesDTO): Promise<string> {
  return DiskAnalysisService.StartScanCustom(scanId, prefs) as unknown as Promise<string>;
}

/* ── AI 结构化分析（AIAnalysisService：脱敏快照 → 只读建议）──────────────── */

import { Call as $RuntimeCall } from "@wailsio/runtime";

/** 分析快照里的一项事实（脱敏元数据，不含路径）。 */
export interface AIAnalysisFact {
  /** 稳定条目 id（规则 id / bundleId / name） */
  id?: string;
  /** 稳定条目名，用于展示与 id 兜底 */
  name: string;
  category?: string;
  sizeBytes?: number;
  sizeMB?: number;
  itemCount?: number;
  fileCount?: number;
  risk?: string;
  selectable?: boolean;
  impact?: string;
  note?: string;
  kind?: string;
  modifiedAt?: string;
  modified?: string;
  [key: string]: unknown;
}

/** 一次结构化分析的输入快照。 */
export interface AIAnalysisRequest {
  domain: "cleanup" | "disk-analysis" | "large-files" | "duplicates" | "startup"
    | "uninstall" | "residues" | "projects" | "ai-assets" | "optimization"
    | "process" | "registry" | "context-menu" | "quarantine" | "privacy"
    | "update" | "history" | "cross";
  userGoal?: string;
  /** 只传脱敏元数据，不要传完整路径或文件内容 */
  items: AIAnalysisFact[];
}

/** 一条结构化建议。 */
export interface AIAnalysisAdvice {
  title: string;
  description: string;
  action: "navigate_to" | "show_details" | "run_scan" | "apply_optimization";
  target: string;
  risk: "informational" | "low" | "elevated";
  reversible: boolean;
  confirmation: string;
  evidence: string[];
  confidence: number;
}

/** 结构化分析结果。 */
export interface AIAnalysisResult {
  schemaVersion: number;
  snapshotId: string;
  domain: string;
  analysis: string;
  suggestions: AIAnalysisAdvice[];
  uncertainties: string[];
  status: "ok" | "fallback" | "disabled" | "timeout" | "rejected" | "connection" | "invalid_response" | "cancelled";
  source: "ai" | "rule";
  usage?: { promptTokens: number | null; completionTokens: number | null } | null;
}

/**
 * 对一组脱敏事实做结构化分析，返回只读建议（动作/目标都经过后端白名单校验）。
 * AI 未启用或失败时后端会返回确定性兜底建议，绝不返回空成功或越界动作。
 */
export async function analyzeAISnapshot(request: AIAnalysisRequest): Promise<AIAnalysisResult> {
  const value = (await $RuntimeCall.ByID(4100000040, request)) as unknown;
  return value as AIAnalysisResult;
}

/**
 * 对「域 + 该域已有扫描结果」做结构化分析。后端按域做字段白名单与路径脱敏，
 * 前端无需手工构造事实列表，也不应把完整路径交给后端外的任何地方。
 * 返回与 analyzeAISnapshot 相同的只读建议结构。
 */
export async function analyzeAISnapshotFromResult(
  domain: AIAnalysisRequest["domain"],
  scanResult: unknown,
): Promise<AIAnalysisResult> {
  const value = (await $RuntimeCall.ByID(4100000042, domain, scanResult)) as unknown;
  return value as AIAnalysisResult;
}

/** 提交对某条建议的反馈（只统计，不存路径）。 */
export async function feedbackAISnapshot(
  snapshotId: string,
  domain: string,
  useful: boolean,
  index: number,
): Promise<{ ok: boolean }> {
  const value = (await $RuntimeCall.ByID(4100000041, snapshotId, domain, useful, index)) as unknown;
  return value as { ok: boolean };
}

/** 反馈统计：按域聚合采纳率。 */
export async function aiFeedbackStats(): Promise<{
  total: number;
  usefulRate: number;
  byDomain: { domain: string; total: number; useful: number; usefulRate: number }[];
}> {
  const value = (await $RuntimeCall.ByID(4100000043)) as unknown;
  return value as {
    total: number;
    usefulRate: number;
    byDomain: { domain: string; total: number; useful: number; usefulRate: number }[];
  };
}

/** 跨域组合分析的输入：多个域的脱敏事实 + 可选目标。 */
export interface AIAnalysisCrossPart {
  domain: AIAnalysisRequest["domain"];
  items: AIAnalysisFact[];
}

/** 对多个域的脱敏事实做跨域关联分析。 */
export async function analyzeAICross(
  parts: AIAnalysisCrossPart[],
  userGoal?: string,
): Promise<AIAnalysisResult> {
  const value = (await $RuntimeCall.ByID(4100000044, { parts, userGoal })) as unknown;
  return value as AIAnalysisResult;
}
