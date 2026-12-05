// ── 生产路径在用的模块 ────────────────────────────────────────────────
// src-tauri 只依赖 system_resources（托盘常驻监控）及其闭包：
// shared / http_client / filesystem::metadata / applications 的进程控制子模块。
// 下面这些模块在默认构建中编译。

pub mod http_client;
mod shared;
pub mod system_resources;

// filesystem 只有 metadata 在生产闭包内（shared 依赖它）；
// 其余子模块（permanent_delete / directory_selection / scan_exclusions …）
// 仅服务 cleanup / storage，归入 migration-reference。
pub(crate) mod filesystem {
    #[cfg(feature = "migration-reference")]
    pub(crate) mod atomic_replace;
    #[cfg(feature = "migration-reference")]
    pub(crate) mod exclusion_paths;
    pub(crate) mod metadata;
    #[cfg(feature = "migration-reference")]
    mod scan_exclusions;
    #[cfg(feature = "migration-reference")]
    pub use scan_exclusions::ScanExclusionOptions;
    #[cfg(feature = "migration-reference")]
    mod directory_selection;
    #[cfg(feature = "migration-reference")]
    mod models;
    #[cfg(feature = "migration-reference")]
    pub(crate) mod permanent_delete;
    #[cfg(all(windows, feature = "migration-reference"))]
    pub(crate) mod permanent_delete_diagnostics;

    #[cfg(feature = "migration-reference")]
    pub use directory_selection::{
        DirectorySelectionOutcome, DirectorySelectionService, ResolvedDirectory,
    };
    #[cfg(feature = "migration-reference")]
    pub use models::{
        PermanentDeleteBatchResult, PermanentDeleteCandidate, PermanentDeleteFailure,
        PermanentDeleteFailureDetails, PermanentDeleteFailureReason, PermanentDeleteFailureStage,
        VolumeInfo,
    };
}

// applications 同理：只有进程控制相关子模块在生产闭包内。
mod applications {
    pub mod force_quit;
    pub mod process_control;
    pub mod quit;
    pub(crate) mod running_identity;

    #[cfg(feature = "migration-reference")]
    pub(crate) mod binary_optimization;
    #[cfg(feature = "migration-reference")]
    pub(crate) mod catalog;
    #[cfg(feature = "migration-reference")]
    pub mod leftovers;
    #[cfg(feature = "migration-reference")]
    pub mod uninstall;
    #[cfg(feature = "migration-reference")]
    pub mod usage;
}

// ── 待迁移的参考实现（生产路径零引用）──────────────────────────────────
// 用 `migration-reference` feature 启用。保留而非删除：它们仍是迁移目标，
// 且内含设备感知的并行调度、增量索引等已验证的设计，值得后续接管。
#[cfg(feature = "migration-reference")]
pub mod ai;
#[cfg(feature = "migration-reference")]
mod cleanup;
#[cfg(feature = "migration-reference")]
mod history;
#[cfg(feature = "migration-reference")]
mod privacy;
#[cfg(feature = "migration-reference")]
mod reporting;
#[cfg(feature = "migration-reference")]
mod startup;
#[cfg(feature = "migration-reference")]
mod storage;
#[cfg(feature = "migration-reference")]
mod system_capabilities;
#[cfg(feature = "migration-reference")]
pub(crate) mod system_inventory;
#[cfg(feature = "migration-reference")]
mod system_maintenance;
#[cfg(feature = "migration-reference")]
mod system_settings;

pub const APPLICATION_IDENTIFIER: &str = "app.cachepal-legacy.desktop";

pub use applications::force_quit::{
    execute as force_quit_running_application, ApplicationForceQuitResult,
    ApplicationForceQuitStatus,
};
#[cfg(feature = "migration-reference")]
pub use applications::leftovers::{
    ApplicationLeftoverActionReason, ApplicationLeftoverActionResult,
    ApplicationLeftoverActionStatus, ApplicationLeftoverCandidate, ApplicationLeftoverConfidence,
    ApplicationLeftoverEvidence, ApplicationLeftoverPlan, ApplicationLeftoverPlanItem,
    ApplicationLeftoverResult, ApplicationLeftoverScanResult, ApplicationLeftoverService,
    ApplicationLeftoverSource,
};
pub use applications::process_control::{
    ApplicationCloseBatchResult, ApplicationCloseMode, ApplicationCloseTargetResult,
    ApplicationCloseTargetStatus, ApplicationQuitStatus,
};
pub use applications::quit::request as request_running_application_quit;
#[cfg(feature = "migration-reference")]
pub use applications::uninstall::{
    ApplicationUninstallActionReason, ApplicationUninstallActionResult,
    ApplicationUninstallActionStatus, ApplicationUninstallBatchPlan,
    ApplicationUninstallBatchPreparation, ApplicationUninstallBatchResult,
    ApplicationUninstallBatchSelection, ApplicationUninstallCandidate,
    ApplicationUninstallCapability, ApplicationUninstallCloseRequest,
    ApplicationUninstallComponent, ApplicationUninstallComponentKind,
    ApplicationUninstallComponentSummary, ApplicationUninstallExecutionItemResult,
    ApplicationUninstallExecutionItemStatus, ApplicationUninstallExecutionProgress,
    ApplicationUninstallExecutionStage, ApplicationUninstallIdentity,
    ApplicationUninstallInspection, ApplicationUninstallInstallerKind, ApplicationUninstallPlan,
    ApplicationUninstallPlanItem, ApplicationUninstallPlatform, ApplicationUninstallRecordState,
    ApplicationUninstallResult, ApplicationUninstallRisk, ApplicationUninstallScanResult,
    ApplicationUninstallService,
};
#[cfg(feature = "migration-reference")]
pub use applications::usage::{ApplicationUsagePersistence, ApplicationUsageService};
#[cfg(feature = "migration-reference")]
pub use cachepal_legacy_platform::{ExcludedNameKind, ScanNameExclusion};
#[cfg(feature = "migration-reference")]
pub use cleanup::{
    CleanupActionKind, CleanupActionReason, CleanupActionResult, CleanupActionStatus,
    CleanupApplicationCloseIdentity, CleanupApplicationCloseRequest, CleanupApplicationIcon,
    CleanupAutomationProfile, CleanupCategory, CleanupExecutionProgress, CleanupExecutionStage,
    CleanupGroup, CleanupPlan, CleanupRequest, CleanupResult, CleanupScanEngineInfo,
    CleanupScanResult, CleanupSourceBlockReason, CleanupSourceDetail, CleanupSourceSelection,
    CleanupSourceSelectionMode, CustomCleanupModifiedTime, CustomCleanupRule, RiskLevel,
    ScanItemStatus, ScanRuleResult, CLEANUP_AUTOMATION_PROFILE_SCHEMA_VERSION,
    CLEANUP_PLAN_SCHEMA_VERSION, CUSTOM_CLEANUP_RULE_SCHEMA_VERSION,
};
#[cfg(feature = "migration-reference")]
pub use cleanup::{CleanupPlanService, CleanupScanService, CleanupService};
#[cfg(feature = "migration-reference")]
pub use filesystem::{
    metadata::diagnostic_path, DirectorySelectionOutcome, DirectorySelectionService,
    PermanentDeleteBatchResult, PermanentDeleteCandidate, PermanentDeleteFailure,
    PermanentDeleteFailureDetails, PermanentDeleteFailureReason, PermanentDeleteFailureStage,
    ResolvedDirectory, ScanExclusionOptions, VolumeInfo,
};
#[cfg(feature = "migration-reference")]
pub use history::{
    ApplicationLeftoverOperationDetails, ApplicationUninstallOperationDetails,
    CleanupOperationDetails, DeepCleanupOperationDetails, FileCleanupHistoryItem,
    FileCleanupHistoryItemStatus, FileCleanupOperationDetails, HistoryService, OperationCategory,
    OperationDetails, OperationOutcome, OperationRecord, PrivacyCleanupHistoryItem,
    PrivacyCleanupHistoryItemStatus, PrivacyCleanupOperationDetails, StartupHistoryItem,
    StartupHistoryItemStatus, StartupHistoryState, StartupManagementOperationDetails,
    SystemOptimizationHistoryItem, SystemOptimizationHistoryItemStatus,
    SystemOptimizationOperationDetails, OPERATION_RECORD_SCHEMA_VERSION,
};
#[cfg(feature = "migration-reference")]
pub use privacy::{
    PrivacyBrowserCloseRequest, PrivacyBrowserCloseRequirement, PrivacyBrowserStatusRequest,
    PrivacyBrowserStatusResult, PrivacyBrowserStatusTarget, PrivacyCapabilityState,
    PrivacyCategory, PrivacyDataKind, PrivacyDetailEntry, PrivacyDetailsPage,
    PrivacyDetailsPresentation, PrivacyDetailsRequest, PrivacyExecutionItemResult,
    PrivacyExecutionItemStatus, PrivacyExecutionPlan, PrivacyExecutionPlanItem,
    PrivacyExecutionProgress, PrivacyExecutionProgressItem, PrivacyExecutionRequest,
    PrivacyExecutionResult, PrivacyExecutionRunRequest, PrivacyExecutionStage, PrivacyImpact,
    PrivacyItem, PrivacyRecommendation, PrivacyScanRequest, PrivacyScanResult, PrivacySensitivity,
    PrivacyService, PrivacySourceCoverage, PrivacyTimeRange, PRIVACY_DETAILS_SCHEMA_VERSION,
    PRIVACY_PLAN_SCHEMA_VERSION, PRIVACY_SCAN_SCHEMA_VERSION,
};
#[cfg(feature = "migration-reference")]
pub use reporting::{
    AnalysisExportFormat, AnalysisExportReceipt, AnalysisReport, BaselineArtifacts,
    BaselineComparisonArtifacts, BaselineComparisonOptions, BenchmarkDatasetArtifacts,
    BenchmarkDatasetOptions, BenchmarkDatasetService, BenchmarkSourceInfo,
    CleanupBaselineComparisonService, CleanupBaselineOptions, CleanupBaselineService,
    EngineBenchmarkArtifacts, EngineBenchmarkComparisonArtifacts, EngineBenchmarkComparisonOptions,
    EngineBenchmarkComparisonService, EngineBenchmarkOptions, EngineBenchmarkService,
};
pub use shared::{
    configure_application_paths, ApplicationPaths, ApplicationRestartGuard, CoreError,
    CoreErrorCode, CoreErrorReason, CoreResult, OperationCancellationToken, ProgressSink,
    TraversalProgress, TraversalStage,
};
#[cfg(feature = "migration-reference")]
pub use startup::{
    StartupAggregateConfiguredState, StartupAggregateControlState, StartupArtifact, StartupCatalog,
    StartupCatalogSummary, StartupChangeFailureReason, StartupChangeItemResult,
    StartupChangeOutcomeStatus, StartupChangePlan, StartupChangePlanItem, StartupChangeResult,
    StartupChangeSelection, StartupChangeSkipReason, StartupChangeSkippedItem,
    StartupChangeWarning, StartupConfiguredState, StartupControlCapability, StartupCoverageReason,
    StartupCoverageStatus, StartupDesiredState, StartupDiagnosticCode, StartupIdentityConfidence,
    StartupOwnerGroup, StartupRuntimeState, StartupScope, StartupService, StartupSourceCoverage,
    StartupSourceKind, StartupSummarySource, StartupTarget, StartupTargetKind, StartupTrigger,
    StartupTrustState, STARTUP_CATALOG_SCHEMA_VERSION, STARTUP_CHANGE_PLAN_SCHEMA_VERSION,
};
#[cfg(feature = "migration-reference")]
pub use storage::analysis::{
    AnalysisCoverage, AnalysisDeleteBatchResult, AnalysisDeleteFailure, AnalysisDeleteResult,
    AnalysisEntrySizeStatus, AnalysisExportRequest, AnalysisRemainderPage,
    AnalysisRemainderRequest, AnalysisResult, AnalysisScanMode, AnalysisService,
    DirectoryEntryInfo, ANALYSIS_SCAN_POLICY_VERSION,
};
#[cfg(feature = "migration-reference")]
pub use storage::duplicates::{
    DuplicateEntryDeletePolicy, DuplicateFileEntry, DuplicateFileService, DuplicateFilesResult,
    DuplicateGroup, DuplicateGroupBatch, DuplicateGroupPage, DuplicateScanLocation,
    DuplicateScanLocationMode,
};
#[cfg(feature = "migration-reference")]
pub use storage::large_files::{
    LargeFileEntry, LargeFileScanMode, LargeFileService, LargeFilesResult,
};
#[cfg(feature = "migration-reference")]
pub use system_maintenance::{
    SystemMaintenanceCatalog, SystemMaintenanceCatalogSummary, SystemMaintenanceCategory,
    SystemMaintenanceExecutionItemResult, SystemMaintenanceExecutionRequest,
    SystemMaintenanceExecutionStatus, SystemMaintenanceFailureReason, SystemMaintenanceItem,
    SystemMaintenanceJob, SystemMaintenanceJobStatus, SystemMaintenanceJobUpdateSink,
    SystemMaintenanceMutationState, SystemMaintenancePlatform, SystemMaintenanceRiskLevel,
    SystemMaintenanceRuntimeState, SystemMaintenanceService, SystemMaintenanceStatus,
    SYSTEM_MAINTENANCE_CATALOG_SCHEMA_VERSION,
};
#[cfg(feature = "migration-reference")]
pub use system_settings::{
    SystemSettingCategory, SystemSettingChangeFailureReason, SystemSettingChangeItemResult,
    SystemSettingChangeOutcomeStatus, SystemSettingChangePlanItem,
    SystemSettingChangeSelectionItem, SystemSettingChangeSkipReason,
    SystemSettingChangeSkippedItem, SystemSettingItem, SystemSettingSelectionKind,
    SystemSettingStatus, SystemSettingTargetState, SystemSettingsCatalog,
    SystemSettingsCatalogSummary, SystemSettingsChangePlan, SystemSettingsChangeResult,
    SystemSettingsChangeSelection, SystemSettingsPlatform, SystemSettingsService,
    SYSTEM_SETTINGS_CATALOG_SCHEMA_VERSION, SYSTEM_SETTINGS_CHANGE_PLAN_SCHEMA_VERSION,
};
