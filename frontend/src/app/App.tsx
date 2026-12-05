import { useShallow } from "zustand/react/shallow";
import { lazy, Suspense, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Events } from "@wailsio/runtime";
import * as Tooltip from "@radix-ui/react-tooltip";
import { useMouseHalo } from "@/lib/mouseHaloEffect";
import { useScrollFade } from "@/lib/useScrollFade";
import {
  Home,
  LayoutDashboard,
  Blocks,
  Activity,
  PackageOpen,
  HardDrive,
  HardDriveDownload,
  FileCog,
  FolderGit2,
  Power,
  History,
  Settings as SettingsIcon,
  Sun,
  Moon,
  X,
  Check,
  SkipForward,
  Loader2,
  ChevronDown,
  ChevronRight,
  PanelLeftClose,
  PanelLeft,
  Globe,
  RefreshCw,
  Languages,
  Users,
  Info,
  CircleHelp,
  Wrench,
  Rocket,
  FileArchive,
  FileSearch,
  Copy,
  PieChart,
  Bot,
  ArchiveRestore,
  ShieldCheck,
  Store,
  MessageSquare,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { useScanStore } from "@/stores/scanStore";
import { subscribeDiskEvents, useDiskAnalysisStore } from "@/stores/diskAnalysisStore";
import { useProjectsScanStore } from "@/stores/projectsScanStore";
import { useSettingsStore } from "@/stores/settingsStore";
import { useSelectionStore } from "@/stores/selectionStore";
import { useTaskStore } from "@/stores/taskStore";
import { showToast } from "@/stores/toastStore";
import { useTheme } from "@/lib/theme";
import { t, useT } from "@/lib/i18n";
import { useUpdateStore } from "@/stores/updateStore";
import { UpdateDialog } from "@/components/UpdateDialog";
import { OFFICIAL_SITE_URL, openExternal } from "@/lib/links";
import type { CacheItem } from "@/services/types";
import { Dashboard } from "@/views/Dashboard";
// 首屏只加载仪表盘；其余视图按需懒加载，缩小首包。
// SourceDetail 由 Dashboard 静态引用，保持静态导入避免重复分块。
const SystemOverview = lazy(() => import("@/views/SystemOverview").then((m) => ({ default: m.SystemOverview })));
const HistoryView = lazy(() => import("@/views/HistoryView").then((m) => ({ default: m.HistoryView })));
const RuleStoreView = lazy(() => import("@/views/RuleStoreView").then((m) => ({ default: m.RuleStoreView })));
const SettingsView = lazy(() => import("@/views/SettingsView").then((m) => ({ default: m.SettingsView })));
import { useChildStore } from "@/stores/childStore";
import { CHILD_KEY_SEP, isChildKey, ruleIdOfKey } from "@/lib/selectionKeys";
import { SourceDetail } from "@/views/SourceDetail";
import { Drawer } from "@/components/Drawer";
import { SettingsModal } from "@/components/SettingsModal";
import { AboutModal } from "@/components/AboutModal";
import { CommunityModal } from "@/components/CommunityModal";
import { GuideModal } from "@/components/GuideModal";
import { CleanProgressPanel } from "@/components/TaskProgressPanel";
import { Button } from "@/components/Button";
import { RegenerabilityPill, TypePill } from "@/components/pills";
import { SizeText } from "@/components/SizeText";
import { diskBreakdown, formatBytes } from "@/lib/format";
import { DiskSegmentsBar } from "@/components/DiskMeterCard";
import { BrandMark } from "@/components/BrandMark";
import { StartupSplash } from "@/components/StartupSplash";
import { Toast } from "@/components/Toast";
import { RecoveryNotice } from "@/components/RecoveryNotice";
import { SelectionBar } from "@/components/SelectionBar";
import { PageShell } from "@/components/PageShell";
import { ScanCoverageNotice } from "@/components/ScanCoverageNotice";
const SkillsView = lazy(() => import("@/views/SkillsView").then((m) => ({ default: m.SkillsView })));
const AiHubView = lazy(() => import("@/views/AiHubView").then((m) => ({ default: m.AiHubView })));
const QuarantineView = lazy(() => import("@/views/QuarantineView").then((m) => ({ default: m.QuarantineView })));
const PrivacyView = lazy(() => import("@/views/PrivacyView").then((m) => ({ default: m.PrivacyView })));
const ProcessView = lazy(() => import("@/views/ProcessView").then((m) => ({ default: m.ProcessView })));
const StartupView = lazy(() => import("@/views/StartupView").then((m) => ({ default: m.StartupView })));
const AppManagementView = lazy(() => import("@/views/AppManagementView").then((m) => ({ default: m.AppManagementView })));
const SlimView = lazy(() => import("@/views/SlimView").then((m) => ({ default: m.SlimView })));
const RegistryView = lazy(() => import("@/views/RegistryView").then((m) => ({ default: m.RegistryView })));
const LargeFilesView = lazy(() => import("@/views/LargeFilesView").then((m) => ({ default: m.LargeFilesView })));
const DuplicatesView = lazy(() => import("@/views/DuplicatesView").then((m) => ({ default: m.DuplicatesView })));
const InstallerView = lazy(() => import("@/views/InstallerView").then((m) => ({ default: m.InstallerView })));
const CleanWorkbenchView = lazy(() => import("@/views/CleanWorkbenchView").then((m) => ({ default: m.CleanWorkbenchView })));
const DiskAnalysisView = lazy(() => import("@/views/DiskAnalysisView").then((m) => ({ default: m.DiskAnalysisView })));
const ProjectsView = lazy(() => import("@/views/ProjectsView").then((m) => ({ default: m.ProjectsView })));
import { Modal } from "@/components/Modal";
import { AIChatButton } from "@/components/AIChatButton";
const SystemMaintenanceView = lazy(() => import("@/views/SystemMaintenanceView").then((m) => ({ default: m.SystemMaintenanceView })));
const SystemOptimizationView = lazy(() => import("@/views/SystemOptimizationView").then((m) => ({ default: m.SystemOptimizationView })));
const AiUsageView = lazy(() => import("@/views/AiUsageView").then((m) => ({ default: m.AiUsageView })));
const AIChatView = lazy(() => import("@/views/AIChatView").then((m) => ({ default: m.AIChatView })));
import { CommandPalette, type CommandItem } from "@/components/CommandPalette";
import { Hint } from "@/components/Hint";

// 懒加载视图的 chunk 预取清单：首帧渲染后空闲时统一拉取（Wails 本地资源，体积小），
// 消除「首次点击菜单 → chunk 未加载 → 内容区短暂空白」的闪动。
const PRELOAD_VIEWS: (() => Promise<unknown>)[] = [
  () => import("@/views/SystemOverview"),
  () => import("@/views/HistoryView"),
  () => import("@/views/RuleStoreView"),
  () => import("@/views/SettingsView"),
  () => import("@/views/SkillsView"),
  () => import("@/views/AiHubView"),
  () => import("@/views/AiUsageView"),
  () => import("@/views/QuarantineView"),
  () => import("@/views/PrivacyView"),
  () => import("@/views/ProcessView"),
  () => import("@/views/StartupView"),
  () => import("@/views/AppManagementView"),
  () => import("@/views/SlimView"),
  () => import("@/views/RegistryView"),
  () => import("@/views/LargeFilesView"),
  () => import("@/views/DuplicatesView"),
  () => import("@/views/InstallerView"),
  () => import("@/views/DiskAnalysisView"),
  () => import("@/views/ProjectsView"),
  () => import("@/views/SystemMaintenanceView"),
  () => import("@/views/SystemOptimizationView"),
];

type View =
  | { name: "overview" }
  | { name: "dashboard" }
  | { name: "rulestore" }
  | { name: "skills" }
  | { name: "aihub" }
  | { name: "aichat" }
  | { name: "aiusage"; agentKey?: string; agentName?: string }
  | { name: "quarantine" }
  | { name: "privacy" }
  | { name: "process" }
  | { name: "startup" }
  | { name: "uninstall" }
  | { name: "slim" }
  | { name: "registry" }
  | { name: "largefiles" }
  | { name: "dupes" }
  | { name: "installer" }
  | { name: "cleanworkbench" }
  | { name: "disk" }
  | { name: "projects" }
  | { name: "maintenance" }
  | { name: "optimization" }
  | { name: "history" }
  | { name: "source"; id: string };

/** 侧边栏主导航：概览 / 清理 / 分析 / AI 工作区 / 隐私与安全 / 系统工具。
 *
 *  可见性规则（重要）：**导航入口一律常驻**，不受设置开关控制。
 *  设置里的 sysmaint* / largeFilesEnabled 等开关决定的是「模块是否参与
 *  自动清理、是否在托盘出现」，不是「入口是否存在」——把入口藏在默认关闭
 *  的开关后面，用户会以为功能被删掉了（这正是之前菜单「消失」的原因）。
 *  模块自身的启用状态由页面内提示与设置项表达。
 *
 *  labelKey 为 null 的组不渲染分组标题（清理置顶、清理历史垫底）。
 *  系统工具条目多，可折叠但默认展开；进入组内页面时自动展开。 */
type NavItem = {
  key: string;
  labelKey: string;
  icon: LucideIcon;
  view: View;
};

type NavGroup = {
  labelKey: string | null;
  /** 是否可折叠；只有条目多的系统工具组使用。 */
  collapsible?: boolean;
  items: NavItem[];
};

const NAV_GROUPS: NavGroup[] = [
  // 概览：设备状态，独立分类置于最顶部。
  {
    labelKey: "nav.group.overview",
    items: [
      { key: "overview", labelKey: "nav.overview", icon: Home, view: { name: "overview" } },
    ],
  },
  // 清理与规则商店：清理是默认首页；规则商店常驻第二位，便于发现社区规则。
  {
    labelKey: null,
    items: [
      { key: "dashboard", labelKey: "nav.scan", icon: LayoutDashboard, view: { name: "dashboard" } },
      { key: "rulestore", labelKey: "nav.rulestore", icon: Store, view: { name: "rulestore" } },
    ],
  },
  // 分析：只读，不删除。
  {
    labelKey: "nav.group.analyze",
    items: [
      { key: "disk", labelKey: "nav.disk", icon: PieChart, view: { name: "disk" } },
      { key: "projects", labelKey: "nav.projects", icon: FolderGit2, view: { name: "projects" } },
      { key: "largefiles", labelKey: "nav.largefiles", icon: FileSearch, view: { name: "largefiles" } },
      { key: "dupes", labelKey: "nav.dupes", icon: Copy, view: { name: "dupes" } },
      { key: "installer", labelKey: "nav.installer", icon: FileArchive, view: { name: "installer" } },
    ],
  },
  // AI 工作区：按 Agent 组织会话、缓存、技能与隔离区。
  {
    labelKey: "nav.group.ai",
    items: [
      { key: "aihub", labelKey: "nav.aihub", icon: Bot, view: { name: "aihub" } },
      { key: "aichat", labelKey: "nav.aichat", icon: MessageSquare, view: { name: "aichat" } },
      { key: "skills", labelKey: "nav.skills", icon: Blocks, view: { name: "skills" } },
      { key: "quarantine", labelKey: "nav.quarantine", icon: ArchiveRestore, view: { name: "quarantine" } },
    ],
  },
  // 隐私与安全：隐私清理 + 注册表残留。
  {
    labelKey: "nav.group.privacy",
    items: [
      { key: "privacy", labelKey: "nav.privacy", icon: ShieldCheck, view: { name: "privacy" } },
      { key: "registry", labelKey: "nav.registry", icon: FileCog, view: { name: "registry" } },
    ],
  },
  // 系统工具：设备状态、应用、启动项、进程、优化、瘦身。条目多，可折叠但默认展开。
  {
    labelKey: "nav.group.system",
    collapsible: true,
    items: [
      { key: "maintenance", labelKey: "nav.maintenance", icon: Wrench, view: { name: "maintenance" } },
      { key: "uninstall", labelKey: "nav.uninstall", icon: PackageOpen, view: { name: "uninstall" } },
      { key: "startup", labelKey: "nav.startup", icon: Power, view: { name: "startup" } },
      { key: "process", labelKey: "nav.process", icon: Activity, view: { name: "process" } },
      { key: "optimization", labelKey: "nav.optimization", icon: Rocket, view: { name: "optimization" } },
      { key: "slim", labelKey: "nav.slim", icon: HardDriveDownload, view: { name: "slim" } },
    ],
  },
  // 不分组：清理历史（次级导航，位于分组之后）
  {
    labelKey: null,
    items: [{ key: "history", labelKey: "nav.history", icon: History, view: { name: "history" } }],
  },
];

/** 扫描来源视图对应的菜单名；source 是清理页钻取视图，归到「清理」。 */
function scanOriginLabelKey(view: View): string {
  if (view.name === "source") return "nav.scan";
  return NAV_GROUPS.flatMap((g) => g.items).find((i) => i.view.name === view.name)?.labelKey ?? "nav.overview";
}

/** 侧边栏导航按钮：展开时显示文字，折叠时仅显示图标并在 hover 时给出提示。 */
function SidebarAction({
  icon: Icon,
  label,
  onClick,
  active = false,
  disabled = false,
  collapsed = false,
  scanning = false,
  scanningDetail,
}: {
  icon: LucideIcon;
  label: string;
  onClick: () => void;
  active?: boolean;
  disabled?: boolean;
  collapsed?: boolean;
  /** 后台扫描中：右侧显示旋转圆环（截图 3 的红框位置）。 */
  scanning?: boolean;
  scanningDetail?: string;
}) {
  const button = (
    <button
      type="button"
      aria-label={scanning ? `${label}（${scanningDetail ?? "扫描中"}）` : label}
      onClick={onClick}
      disabled={disabled}
      className={`icon-tilt focus-ring interactive relative flex h-[var(--control-h-lg)] items-center rounded-lg text-sm disabled:cursor-not-allowed disabled:opacity-40 ${
        collapsed ? "w-full justify-center px-0" : "gap-2.5 px-3"
      } ${
        active
          ? "bg-accent-soft font-medium text-accent"
          : "text-text-secondary hover:bg-surface-2 hover:text-text"
      }`}
    >
      <Icon size={16} className="shrink-0" />
      {!collapsed && <span className="truncate">{label}</span>}
      {scanning && (
        <span
          className={`flex shrink-0 items-center text-accent ${collapsed ? "absolute right-1 top-1" : "ml-auto"}`}
          aria-hidden="true"
          title={scanningDetail ?? "扫描中"}
        >
          <Loader2 size={collapsed ? 12 : 14} className="animate-spin" />
        </span>
      )}
    </button>
  );

  if (!collapsed) return button;

  return (
    <Tooltip.Root>
      <Tooltip.Trigger asChild>{button}</Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content
          side="right"
          sideOffset={10}
          collisionPadding={8}
          className="z-50 select-none rounded-sm bg-text px-3 py-1.5 text-xs font-medium text-surface shadow-card"
        >
          {label}
          <Tooltip.Arrow className="fill-text" width={10} height={5} />
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

/** 顶栏 / 标题栏里的图标按钮，不参与窗口拖拽（否则点击会被当成拖动）。 */
function ChromeButton({
  label,
  onClick,
  children,
}: {
  label: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <Hint content={label}><button
      type="button"
      aria-label={label}
      onClick={onClick}
      style={{ ["--wails-draggable" as string]: "no-drag" }}
      className="icon-tilt focus-ring interactive flex h-[var(--control-h)] min-w-[var(--control-h)] items-center justify-center gap-1 rounded-lg px-1.5 text-text-secondary hover:bg-accent-soft hover:text-accent"
    >
      {children}
    </button></Hint>
  );
}

function Sidebar({
  view,
  onNavigate,
  collapsed,
  onCollapse,
  onExpand,
  onOpenSettings,
  onOpenAbout,
  onOpenCommunity,
  headerScanLabel,
  headerScanPercent,
  onShowScan,
}: {
  view: View;
  onNavigate: (v: View) => void;
  collapsed: boolean;
  onCollapse: () => void;
  onExpand: () => void;
  onOpenSettings: () => void;
  onOpenAbout: () => void;
  onOpenCommunity: () => void;
  headerScanLabel?: string;
  headerScanPercent?: number | null;
  onShowScan?: () => void;
}) {
  const t = useT();
  // 侧栏进度指示只读全局扫描相位：切菜单后视图卸载，扫描仍在进行。
  const diskScanning = useDiskAnalysisStore((s) => s.phase === "scanning");
  const projectsScanning = useProjectsScanStore((s) => s.phase === "scanning");
  const dashboardScanning = useScanStore((s) => s.state === "scanning");
  // 可折叠分组（系统工具）默认展开；用户手动收起后，跳转进组内页面时自动展开。
  const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(() => new Set());
  useEffect(() => {
    for (const group of NAV_GROUPS) {
      if (!group.collapsible || !group.labelKey) continue;
      const containsActive = group.items.some(
        (item) =>
          item.key === view.name || (item.key === "dashboard" && view.name === "source"),
      );
      if (!containsActive) continue;
      setCollapsedGroups((prev) => {
        if (!prev.has(group.labelKey as string)) return prev;
        const next = new Set(prev);
        next.delete(group.labelKey as string);
        return next;
      });
    }
  }, [view.name]);

  return (
    <Tooltip.Provider delayDuration={300} skipDelayDuration={100} disableHoverableContent>
      <div className="relative shrink-0">
        <nav
          className={`material flex h-full flex-col border-r border-border ${
            collapsed
              ? "w-[var(--layout-sidebar-collapsed-width)]"
              : "w-[var(--layout-sidebar-expanded-width)]"
          }`}
        >
          {/* 顶部标题栏只负责窗口拖拽与红绿灯占位；折叠按钮独立放在侧栏外。 */}
          <div
            className="flex h-[var(--titlebar-h)] shrink-0 items-center pt-2 pr-2"
            style={{ ["--wails-draggable" as string]: "drag" }}
          >
            <span className="w-[88px] shrink-0" aria-hidden="true" />
          </div>

          {/* 品牌区：展开时显示 Logo 与名称，折叠时只保留居中 Logo。 */}
          <div
            className={`min-w-0 items-center pt-3 ${
              collapsed ? "flex justify-center px-2" : "flex gap-2.5 px-5"
            }`}
          >
            <BrandMark variant="breathe" size={32} title={t("CachePal 吉祥物")} />
            {!collapsed && (
              <div className="min-w-0 leading-tight">
                <div className="truncate text-md font-semibold">CachePal</div>
                <div className="truncate text-2xs text-text-muted">{t("AI 缓存管家")}</div>
              </div>
            )}
          </div>

          {/* 主导航：概览 / 清理 / 分析 / AI 工作区 / 隐私与安全 / 系统工具。
            入口常驻，不随设置开关隐藏；条目多于窗口高度时本区域独立滚动。 */}
          <div
            className={`sidebar-nav-scroll flex min-h-0 flex-1 flex-col overflow-y-auto ${
              collapsed ? "gap-1 p-2 pt-1" : "p-3 pt-2"
            }`}
          >
            {NAV_GROUPS.map((group, groupIdx) => {
              const { labelKey, items, collapsible } = group;
              if (items.length === 0) return null;
              const groupKey = labelKey ?? `plain-${groupIdx}`;
              const isCollapsed = !collapsed && labelKey ? collapsedGroups.has(labelKey) : false;
              return (
                <div key={groupKey} className={`flex flex-col gap-0.5 ${collapsed ? "pb-2 last:pb-0" : ""}`}>
                  {!collapsed && labelKey &&
                    (collapsible ? (
                      <button
                        type="button"
                        aria-expanded={!isCollapsed}
                        onClick={() =>
                          setCollapsedGroups((prev) => {
                            const next = new Set(prev);
                            if (next.has(labelKey)) next.delete(labelKey);
                            else next.add(labelKey);
                            return next;
                          })
                        }
                        className="focus-ring interactive flex items-center justify-between rounded-lg px-3 pb-1 pt-3 text-2xs font-medium text-text-muted hover:text-text"
                      >
                        <span>{t(labelKey)}</span>
                        <span className="flex items-center gap-1">
                          {isCollapsed && <span className="tabular">{items.length}</span>}
                          <ChevronDown
                            size={12}
                            className={`transition-transform duration-[var(--motion-fast)] ${
                              isCollapsed ? "-rotate-90" : ""
                            }`}
                          />
                        </span>
                      </button>
                    ) : (
                      <div className="px-3 pb-1 pt-3 text-2xs font-medium text-text-muted">{t(labelKey)}</div>
                    ))}
                  {!isCollapsed &&
                    items.map(({ key, labelKey: itemLabelKey, icon, view: target }) => {
                      // 钻取到来源详情时，始终高亮扫描入口。
                      const isActive =
                        key === "dashboard"
                          ? view.name === "dashboard" || view.name === "source"
                          : view.name === key;
                      // 后台扫描的菜单项显示旋转圆环；点进去能看到进度或结果。
                      const scanning =
                        (key === "disk" && diskScanning) ||
                        (key === "projects" && projectsScanning) ||
                        (key === "dashboard" && dashboardScanning);
                      return (
                        <SidebarAction
                          key={key}
                          icon={icon}
                          label={t(itemLabelKey)}
                          active={isActive}
                          collapsed={collapsed}
                          scanning={scanning}
                          scanningDetail={scanning ? t("后台扫描中，点击查看进度") : undefined}
                          onClick={() => onNavigate(target)}
                        />
                      );
                    })}
                </div>
              );
            })}
          </div>

          {/* 底部：展开时左「用户社群」右「设置/关于」；折叠时全部收成图标。 */}
          <div className="border-t border-border p-2">
            {collapsed ? (
              <div className="flex flex-col items-center gap-1">
                <SidebarAction icon={Users} label={t("用户群")} collapsed onClick={onOpenCommunity} />
                <SidebarAction icon={SettingsIcon} label={t("设置")} collapsed onClick={onOpenSettings} />
                <SidebarAction icon={Info} label={t("关于")} collapsed onClick={onOpenAbout} />
              </div>
            ) : (
              <div className="flex items-center justify-between gap-1">
                <button
                  type="button"
                  onClick={onOpenCommunity}
                  className="icon-tilt focus-ring interactive group flex h-[var(--control-h-lg)] min-w-0 items-center gap-2 rounded-lg px-2 text-sm text-text-secondary hover:bg-surface-2 hover:text-accent"
                >
                  <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md bg-accent-soft text-accent">
                    <Users size={14} />
                  </span>
                  <span className="truncate">{t("用户群")}</span>
                  <ChevronRight size={13} className="shrink-0 opacity-60 transition-colors duration-[var(--motion-fast)]" />
                </button>
                <ChromeButton label={t("设置")} onClick={onOpenSettings}>
                  <SettingsIcon size={16} />
                </ChromeButton>
                <ChromeButton label={t("关于")} onClick={onOpenAbout}>
                  <Info size={16} />
                </ChromeButton>
              </div>
            )}
          </div>
        </nav>
        {/* 贴在侧栏右边缘外侧，与红绿灯垂直对齐，不参与侧栏宽度与折叠。 */}
        <div className="absolute left-full top-[11px] z-20 ml-2 flex items-center gap-2">
          <ChromeButton
            label={collapsed ? t("top.expand") : t("top.collapse")}
            onClick={collapsed ? onExpand : onCollapse}
          >
            {collapsed ? <PanelLeft size={16} /> : <PanelLeftClose size={16} />}
          </ChromeButton>
          {headerScanLabel && (
            <button
              type="button"
              onClick={onShowScan}
              aria-label={`${headerScanLabel} · ${t("扫描中")}${headerScanPercent != null ? ` ${headerScanPercent}%` : ""}，点击查看进度`}
              style={{ ["--wails-draggable" as string]: "no-drag" }}
              className="focus-ring interactive flex h-[var(--control-h)] min-w-[var(--control-h)] items-center justify-center gap-1.5 whitespace-nowrap rounded-lg border border-border bg-surface px-2 tabular text-xs text-text-secondary hover:text-accent"
            >
              <Loader2 size={13} className="animate-spin text-accent" />
              <span>
                {headerScanLabel} · {t("扫描中")}
                {headerScanPercent != null && ` ${headerScanPercent}%`}
              </span>
            </button>
          )}
        </div>
      </div>
    </Tooltip.Provider>
  );
}

/** 顶栏左侧磁盘条：磁盘名 + 已使用/总量 + 四段比例条（macOS 存储式样），可用量在条内。 */
function DiskSummary() {
  const disk = useScanStore((s) => s.headerDisk ?? s.summary?.disk);
  const sources = useScanStore((s) => s.summary?.sources);
  if (!disk) {
    return (
      <div
        className="flex h-[var(--control-h)] w-[280px] shrink-0 items-center rounded-lg px-3 text-2xs text-text-muted"
        style={{
          background: "linear-gradient(100deg, var(--accent-soft), transparent)",
          border: "1px solid var(--accent-soft)",
        }}
      >
        {t("加载磁盘信息…")}
      </div>
    );
  }
  const d = diskBreakdown(disk, sources);
  return (
    <Hint content={`${disk.label} · ${t("已使用")} ${formatBytes(d.usedBytes)}/${formatBytes(d.totalBytes)}`}><div
      className="flex h-9 w-[280px] shrink-0 flex-col justify-center gap-1.5 rounded-lg px-3"
      style={{
        background: "linear-gradient(100deg, var(--accent-soft) 0%, transparent 100%)",
        border: "1px solid var(--accent-soft)",
        boxShadow: "var(--shadow-card)",
      }}
    >
      <div className="flex items-center justify-between gap-3 leading-none">
        <span className="flex min-w-0 items-center gap-1.5">
          <HardDrive size={13} className="shrink-0 text-accent" aria-hidden="true" />
          <span className="truncate text-xs font-medium text-text">{disk.label}</span>
        </span>
        <span className="tabular shrink-0 text-2xs text-text-secondary tabular-nums">
          {t("已使用")} {formatBytes(d.usedBytes)}/{formatBytes(d.totalBytes)}
        </span>
      </div>
      <DiskSegmentsBar d={d} className="h-1" showFreeLabel={false} accentOnly />
    </div></Hint>
  );
}

/** 主区域顶栏：右侧为更新 / 主题 / 语言；侧栏折叠入口独立悬浮在侧栏右边缘外侧。 */
function TopBar({
  theme,
  onToggleTheme,
  lang,
  onToggleLang,
  onCheckUpdate,
  onOpenWebsite,
  onOpenGuide,
  updateAvailable,
  onOpenChat,
}: {
  theme: "light" | "dark";
  onToggleTheme: () => void;
  lang: "zh" | "en";
  onToggleLang: () => void;
  onCheckUpdate: () => void;
  onOpenWebsite: () => void;
  onOpenGuide: () => void;
  updateAvailable: boolean;
  onOpenChat: () => void;
}) {
  const t = useT();
  return (
    <div
      className="material relative flex h-[var(--titlebar-h)] shrink-0 items-center gap-1 border-b border-border pt-2 pr-3"
      style={{ ["--wails-draggable" as string]: "drag" }}
    >
      {/* 磁盘余量：顶栏水平垂直居中（绝对定位，不受 pt-2 影响）。 */}
      <div className="pointer-events-none absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2">
        <DiskSummary />
      </div>
      {/* 占位，把右侧按钮推到最右 */}
      <div className="flex-1" />
      <AIChatButton onOpenChat={onOpenChat} />
      <Hint content={t("访问官网")}><button
        type="button"
        onClick={onOpenWebsite}
        aria-label={t("访问官网")}
        style={{ ["--wails-draggable" as string]: "no-drag" }}
        className="focus-ring interactive group mr-1 flex h-[var(--control-h)] items-center gap-1.5 rounded-lg px-2 text-xs text-text-secondary hover:bg-accent-soft hover:text-accent"
      >
        <Globe size={15} className="transition-transform duration-[var(--motion-base)] ease-[var(--motion-ease)] group-hover:rotate-12" />
        <span className="relative">
          {t("官网")}
          <span className="absolute -bottom-0.5 left-0 h-px w-full bg-accent opacity-0 transition-opacity duration-[var(--motion-fast)] group-hover:opacity-100" />
        </span>
      </button></Hint>
      <ChromeButton label={updateAvailable ? t("top.updateAvailable") : t("top.checkUpdate")} onClick={onCheckUpdate}>
        {/* 有新版本（已发现、下载中或已下载）时，图标右上角显示角标。 */}
        <span className="relative flex items-center justify-center">
          <RefreshCw size={16} />
          {updateAvailable && (
            <span className="absolute -right-0.5 -top-0.5 h-2 w-2 rounded-full bg-accent ring-2 ring-surface" />
          )}
        </span>
      </ChromeButton>
      <ChromeButton
        label={theme === "light" ? t("top.toDark") : t("top.toLight")}
        onClick={onToggleTheme}
      >
        {/* 图标交叉淡入并旋转，避免硬切换。 */}
        <span
          className="relative flex h-4 w-4 items-center justify-center"
          style={{
            transform: `rotate(${theme === "light" ? 0 : 180}deg)`,
            transition: "transform 200ms ease-out",
          }}
        >
          <span className="absolute transition-opacity duration-200" style={{ opacity: theme === "light" ? 1 : 0 }}>
            <Moon size={16} />
          </span>
          <span className="absolute transition-opacity duration-200" style={{ opacity: theme === "light" ? 0 : 1 }}>
            <Sun size={16} />
          </span>
        </span>
      </ChromeButton>
      <ChromeButton
        label={t("top.switchLang")}
        onClick={onToggleLang}
      >
        <Languages size={16} />
        <span className="text-2xs font-medium">{t("top.langShort")}</span>
      </ChromeButton>
      {/* 操作指南：参考图版式，内容按 CachePal 实际流程编写。 */}
      <ChromeButton label={t("操作指南")} onClick={onOpenGuide}>
        <CircleHelp size={16} />
      </ChromeButton>
    </div>
  );
}

export function App() {
  const mouseHaloEnabled = useSettingsStore((s) => s.settings.mouseHaloEnabled);
  useMouseHalo(mouseHaloEnabled);
  // 默认落在「清理」页：首屏先回答“空间去哪了、能清多少”。
  // 设备状态概览移入维护分组，不再占据启动首屏。
  const [view, setView] = useState<View>({ name: "overview" });
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [drawerOpen, setDrawerOpen] = useState(false);
  // 勾选「仅测量」项时的确认：确认前先撤销勾选，确认后再放回清单。
  const [measurePending, setMeasurePending] = useState<{
    keys: string[];
    labels: string[];
    allNoPathDelete: boolean;
  } | null>(null);
  const confirmedMeasureKeys = useRef<Set<string>>(new Set());
  const prevSelected = useRef<Set<string>>(new Set(useSelectionStore.getState().selected));
  // 托盘事件只注册一次；用 ref 取最新的清理入口，避免 effect 依赖导致重复订阅。
  const requestCleanRef = useRef<() => void>(() => {});
  const [undoToast, setUndoToast] = useState(false);
  const [detailOpen, setDetailOpen] = useState(false);
  const undoListRef = useScrollFade<HTMLDivElement>();
  // 设置改为居中模态弹窗（背景虚化），不再是主区路由页。
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsSection, setSettingsSection] = useState("general");
  const [aboutOpen, setAboutOpen] = useState(false);
  const [communityOpen, setCommunityOpen] = useState(false);
  const [guideOpen, setGuideOpen] = useState(false);
  // 语言切换目前只改变按钮状态，界面文案尚未国际化。
  const lang = useSettingsStore((s) => s.settings.language) === "en" ? "en" : "zh";
  const { theme, toggle } = useTheme();
  const tHook = useT();

  const summary = useScanStore((s) => s.summary);
  const scanState = useScanStore((s) => s.state);
  const startScan = useScanStore((s) => s.startScan);
  const loadDisk = useScanStore((s) => s.loadDisk);
  const loadLastScan = useScanStore((s) => s.loadLastScan);
  const scanError = useScanStore((s) => s.error);
  const clearScanError = useScanStore((s) => s.clearError);
  const setScanBackground = useScanStore((s) => s.setBackground);
  // 只订阅派生出的百分比数字：订阅 progress 对象会让每次进度事件
  // 重新执行整个 App 组件树（侧栏/顶栏/当前视图全部重渲染）。
  const backgroundScanPercent = useScanStore((s) => {
    const progress = s.progress;
    if (!progress || progress.total <= 0) return null;
    return Math.min(100, Math.round((progress.done / progress.total) * 100));
  });
  const cleanupScanning = scanState === "scanning";
  const diskScanning = useDiskAnalysisStore((s) => s.phase === "scanning");
  const projectsScanning = useProjectsScanStore((s) => s.phase === "scanning");

  // 记录各扫描的发起菜单；只要当前菜单不是来源菜单，header 就显示扫描指示。
  const scanOrigins = useRef<Partial<Record<"cleanup" | "disk" | "projects", { view: View; startedAt: number }>>>({});
  const prevScanning = useRef({ cleanup: false, disk: false, projects: false });
  useEffect(() => {
    const active = { cleanup: cleanupScanning, disk: diskScanning, projects: projectsScanning };
    for (const kind of ["cleanup", "disk", "projects"] as const) {
      if (active[kind] && !prevScanning.current[kind]) scanOrigins.current[kind] = { view, startedAt: Date.now() };
      if (!active[kind]) delete scanOrigins.current[kind];
      prevScanning.current[kind] = active[kind];
    }
  }, [cleanupScanning, diskScanning, projectsScanning, view]);

  const headerScan = useMemo(() => {
    const candidates = [
      { kind: "cleanup" as const, active: cleanupScanning, origin: scanOrigins.current.cleanup, percent: backgroundScanPercent },
      { kind: "disk" as const, active: diskScanning, origin: scanOrigins.current.disk, percent: null },
      { kind: "projects" as const, active: projectsScanning, origin: scanOrigins.current.projects, percent: null },
    ]
      .filter((c) => c.active && c.origin && view.name !== c.origin.view.name)
      .sort((a, b) => (b.origin?.startedAt ?? 0) - (a.origin?.startedAt ?? 0));
    const first = candidates[0];
    if (!first?.origin) return null;
    return {
      kind: first.kind,
      origin: first.origin.view,
      labelKey: scanOriginLabelKey(first.origin.view),
      percent: first.percent,
    };
  }, [cleanupScanning, diskScanning, projectsScanning, view, backgroundScanPercent]);

  const permissionPrompt = useScanStore((s) => s.permissionPrompt);
  const permissionPaths = useScanStore((s) => s.permissionPaths);
  const dismissPermissionPrompt = useScanStore((s) => s.dismissPermissionPrompt);
  const openPermissionSettings = useScanStore((s) => s.openPermissionSettings);
  const scanCoverage = useScanStore((s) => s.summary?.coverage);
  const selected = useSelectionStore((s) => s.selected);
  const clear = useSelectionStore((s) => s.clear);
  const loadSettings = useSettingsStore((s) => s.load);
  const task = useTaskStore(useShallow((s) => ({ items: s.items, lastResult: s.lastResult, phase: s.phase, runClean: s.runClean, undoLast: s.undoLast, undoing: s.undoing })));

  // 命令面板：与侧栏共用同一份 NAV_GROUPS，避免出现第二套导航真相源。
  const commandItems = useMemo<CommandItem[]>(() => {
    const nav: CommandItem[] = NAV_GROUPS.flatMap((group) =>
      group.items.map((item) => ({
        id: `nav:${item.key}`,
        label: tHook(item.labelKey),
        hint: group.labelKey ? tHook(group.labelKey) : undefined,
        group: tHook("导航"),
        icon: item.icon,
        keywords: item.key,
        run: () => setView(item.view),
      })),
    );
    return [
      ...nav,
      {
        id: "action:scan",
        label: tHook("开始扫描"),
        group: tHook("操作"),
        icon: RefreshCw,
        keywords: "scan clean",
        run: () => {
          setView({ name: "dashboard" });
          void startScan();
        },
      },
      {
        id: "action:settings",
        label: tHook("打开设置"),
        group: tHook("操作"),
        icon: SettingsIcon,
        keywords: "settings preferences",
        run: () => setSettingsOpen(true),
      },
      {
        id: "action:theme",
        label: theme === "light" ? tHook("切换到深色模式") : tHook("切换到浅色模式"),
        group: tHook("操作"),
        icon: theme === "light" ? Moon : Sun,
        keywords: "theme dark light",
        run: toggle,
      },
      {
        id: "action:guide",
        label: tHook("操作指南"),
        group: tHook("帮助"),
        icon: CircleHelp,
        keywords: "guide help",
        run: () => setGuideOpen(true),
      },
    ];
  }, [tHook, theme, toggle, startScan]);

  // 更新：启动后开始轮询后端状态（自动检查由后端每天完成）；顶栏按钮打开弹窗。
  const openUpdate = useUpdateStore((s) => s.openDialog);
  const initUpdate = useUpdateStore((s) => s.init);
  const updateAvailable = useUpdateStore((s) => {
    const st = s.status?.state;
    return st === "found" || st === "downloading" || st === "ready";
  });
  useEffect(() => {
    void initUpdate();
  }, [initUpdate]);

  // 磁盘扫描事件在 App 层常驻订阅：视图卸载（切菜单）后进度与完成事件仍能落库，
  // 否则回到页面时相位会永远停在 scanning。
  useEffect(() => subscribeDiskEvents(), []);

  // 清理进行中：Esc 不得关闭任何弹窗或隐藏唯一的进度信号。capture 阶段拦截，
  // 覆盖 Modal/Drawer 各自注册的 window keydown 监听。
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (useTaskStore.getState().phase !== "cleaning") return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  // 托盘菜单动作：跳转视图、开始扫描或清理选中项。事件载荷按 Wails3 的多种包装形式解包。
  useEffect(() => {
    return Events.On("tray:navigate", (e: any) => {
      const raw = e?.data ?? e;
      const action = Array.isArray(raw) ? raw[0] : raw;
      if (action === "scan") {
        setView({ name: "dashboard" });
        void startScan();
        return;
      }
      if (action === "clean") {
        setView({ name: "dashboard" });
        if (useSelectionStore.getState().selected.size === 0) {
          showToast(t("请先勾选要清理的项"), "info");
          return;
        }
        // 走现有 requestClean：按设置弹清单或直接清理，保留风险确认闸门。
        requestCleanRef.current();
        return;
      }
      if (action === "hub") setView({ name: "dashboard" });
      if (action === "history") setView({ name: "history" });
      if (action === "dashboard") setView({ name: "dashboard" });
      if (action === "settings") setSettingsOpen(true);
      if (action === "update") openUpdate();
      if (action === "settingsChanged") void loadSettings();
    });
  }, [startScan, openUpdate, loadSettings]);

  // 启动即取磁盘容量与上次扫描结果；两者都不触发全量扫描。
  useEffect(() => {
    void loadDisk();
    void loadLastScan();
  }, [loadDisk, loadLastScan]);

  // 首帧渲染后空闲时预取全部懒加载视图 chunk，首次点击菜单不再有空白帧。
  useEffect(() => {
    const preload = () => { PRELOAD_VIEWS.forEach((load) => void load()); };
    const w = window as typeof window & {
      requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => number;
      cancelIdleCallback?: (id: number) => void;
    };
    if (typeof w.requestIdleCallback === "function") {
      const id = w.requestIdleCallback(preload, { timeout: 3000 });
      return () => w.cancelIdleCallback?.(id);
    }
    const timer = window.setTimeout(preload, 300);
    return () => window.clearTimeout(timer);
  }, []);

  // 启动后是否后台自动扫描由设置 autoScanOnLaunch 决定。设置加载完成后只判断一次，
  // 之后的重新扫描仍走各视图里的按钮。
  const settingsLoaded = useSettingsStore((s) => s.loaded);
  const autoScanOnLaunch = useSettingsStore((s) => s.settings.autoScanOnLaunch);
  const launchScanDecided = useRef(false);
  useEffect(() => {
    if (!settingsLoaded || launchScanDecided.current) return;
    launchScanDecided.current = true;
    if (autoScanOnLaunch && scanState === "idle" && !summary) void startScan();
  }, [settingsLoaded, autoScanOnLaunch, scanState, summary, startScan]);

  // 扫描完成后回到扫描概览，用户从来源列表点击后再进入左右分屏清理页。
  // 已在结果页重新扫描时保留当前上下文，避免扫描期间打断用户正在查看的来源。
  const previousScanState = useRef(scanState);
  useEffect(() => {
    if (previousScanState.current === "scanning" && scanState === "done") {
      setView((current) => (current.name === "source" ? current : { name: "dashboard" }));
    }
    previousScanState.current = scanState;
  }, [scanState]);

  // ⌘\ 切换侧边栏，与 SkillHub 快捷键一致。
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === "\\") {
        e.preventDefault();
        setSidebarOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // ⌘K / Ctrl+K 打开命令面板。清理进行中不打开，避免遮住唯一进度信号。
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey) || e.key.toLowerCase() !== "k") return;
      e.preventDefault();
      if (useTaskStore.getState().phase === "cleaning") return;
      setPaletteOpen((v) => !v);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // 视图保活：访问过的视图保留实例，扫描结果、筛选与滚动位置在切换菜单后不丢，
  // 不再自动重扫；刷新只由各页的「重新扫描 / 刷新」按钮触发。
  // 带 id 的 source 仍按当前路由渲染（依赖 summary 派生的来源对象，不扫描）。
  const keptViews = useRef<string[]>([]);
  if (view.name !== "source" && !keptViews.current.includes(view.name)) {
    keptViews.current.push(view.name);
  }

  const renderKeptView = (name: string): ReactNode => {
    switch (name) {
      case "overview":
        return (
          <SystemOverview
            onOpenScan={() => setView({ name: "dashboard" })}
            onOpenAnalysis={() => setView({ name: "dashboard" })}
            onOpenAgents={() => setView({ name: "skills" })}
            onOpenHistory={() => setView({ name: "history" })}
          />
        );
      case "dashboard":
        return <Dashboard onOpenSource={(id) => setView({ name: "source", id })} />;
      case "rulestore": return <RuleStoreView />;
      case "skills": return <SkillsView />;
      case "aihub":
        return (
          <AiHubView
            onNavigate={(next, agentKey, agentName) =>
              setView({ name: next, agentKey, agentName } as View)
            }
          />
        );
      case "aichat": return <AIChatView />;
      case "quarantine": return <QuarantineView />;
      case "privacy": return <PrivacyView />;
      case "optimization": return <SystemOptimizationView />;
      case "maintenance":
        return <SystemMaintenanceView onNavigate={(next) => setView(next as View)} onOpenSettings={() => setSettingsOpen(true)} />;
      case "process": return <ProcessView />;
      case "startup": return <StartupView />;
      case "uninstall": return <AppManagementView />;
      case "slim": return <SlimView />;
      case "registry": return <RegistryView />;
      case "largefiles": return <LargeFilesView />;
      case "dupes": return <DuplicatesView />;
      case "installer": return <InstallerView />;
      case "cleanworkbench":
        return <CleanWorkbenchView onNavigate={(next) => setView({ name: next } as View)} />;
      case "disk": return <DiskAnalysisView />;
      case "projects": return <ProjectsView />;
      case "history": return <HistoryView />;
      case "aiusage":
        return (
          <AiUsageView
            agentKey={view.name === "aiusage" ? view.agentKey : undefined}
            agentName={view.name === "aiusage" ? view.agentName : undefined}
            onBack={() => setView({ name: "aihub" })}
          />
        );
      default: return null;
    }
  };

  // 保活视图从隐藏切回可见时补一次 resize，让依赖容器尺寸的图表/浮层重新测量。
  useEffect(() => {
    window.dispatchEvent(new Event("resize"));
  }, [view.name]);

  const source =
    view.name === "source" ? summary?.sources.find((s) => s.id === view.id) : undefined;

  const itemById = useMemo(() => {
    const m = new Map<string, CacheItem>();
    summary?.sources.forEach((s) => s.items.forEach((i) => m.set(i.id, i)));
    return m;
  }, [summary]);

  const kids = useChildStore((s) => s.kids);
  const clearKids = useChildStore((s) => s.clear);
  useEffect(() => {
    // 新扫描会作废后端的子项快照，前端列表同步清空。
    clearKids();
  }, [summary, clearKids]);

  // 所有勾选入口（扫描概览、明细页、按空间勾选）统一在这里拦截：
  // 新增的 measure_only 未确认前先撤销勾选，弹窗确认后再放回。
  useEffect(() => {
    const added = Array.from(selected).filter((k) => !prevSelected.current.has(k));
    prevSelected.current = new Set(selected);
    // 取消勾选后再次勾选仍需重新确认。
    for (const k of Array.from(confirmedMeasureKeys.current)) {
      if (!selected.has(k)) confirmedMeasureKeys.current.delete(k);
    }
    const pending = added.filter((k) => {
      if (confirmedMeasureKeys.current.has(k)) return false;
      const ruleId = isChildKey(k) ? ruleIdOfKey(k) : k;
      return itemById.get(ruleId)?.risk === "measure_only";
    });
    if (pending.length === 0) return;

    const reverted = new Set(selected);
    pending.forEach((k) => reverted.delete(k));
    useSelectionStore.setState({ selected: reverted });
    prevSelected.current = reverted;

    const labels = pending.map((k) => {
      const ruleId = isChildKey(k) ? ruleIdOfKey(k) : k;
      const parent = itemById.get(ruleId);
      const child = isChildKey(k) ? (kids[ruleId] ?? []).find((x) => x.key === k) : undefined;
      return child ? `${parent?.displayName ?? ruleId} · ${child.name}` : parent?.displayName ?? k;
    });
    const allNoPathDelete = pending.every((k) => {
      const ruleId = isChildKey(k) ? ruleIdOfKey(k) : k;
      return itemById.get(ruleId)?.noPathDelete === true;
    });
    setMeasurePending({ keys: pending, labels, allNoPathDelete });
  }, [selected, itemById, kids]);

  const selectedRuleIds = useMemo(() => Array.from(new Set(Array.from(selected).filter(isChildKey).map(ruleIdOfKey))), [selected]);
  const selectedChildLists = useChildStore(useShallow((s) => selectedRuleIds.map((id) => s.kids[id])));
  const selectedChildren = useMemo(() => new Map(selectedChildLists.flatMap((list) => (list ?? []).map((child) => [child.key, child] as const))), [selectedChildLists]);

  // 清单行：规则键取规则名与大小；子项键取子项名与大小（来自 childStore）。
  const selectedItems = useMemo(() => {
    const rows: {
      id: string;
      displayName: string;
      bytes: number;
      kind: CacheItem["kind"];
      regenerability: CacheItem["regenerability"];
      risk?: string;
      impactWarning?: string;
      rebuildCost?: string;
      rebuildCostNote?: string;
      requiresNetwork?: boolean;
      shared?: boolean;
      affectsLoginState?: boolean;
      postCleanHint?: string;
      noPathDelete?: boolean;
    }[] = [];
    for (const key of selected) {
      if (isChildKey(key)) {
        const ruleId = ruleIdOfKey(key);
        const parent = itemById.get(ruleId);
        if (!parent) continue;
        const c = selectedChildren.get(key);
        const fallback = key.slice(key.indexOf(CHILD_KEY_SEP) + 1).split(/[\\/]/).pop() ?? key;
        rows.push({
          id: key,
          displayName: `${parent.displayName} · ${c?.name ?? fallback}`,
          bytes: c?.sizeBytes ?? 0,
          kind: parent.kind,
          regenerability: parent.regenerability,
          risk: parent.risk,
          impactWarning: parent.impactWarning,
          rebuildCost: parent.rebuildCost,
          rebuildCostNote: parent.rebuildCostNote,
          requiresNetwork: parent.requiresNetwork,
          shared: parent.shared,
          affectsLoginState: parent.affectsLoginState,
          postCleanHint: parent.postCleanHint,
          noPathDelete: parent.noPathDelete,
        });
      } else {
        const item = itemById.get(key);
        if (!item) continue;
        rows.push({
          id: key,
          displayName: item.displayName,
          bytes: item.bytes,
          kind: item.kind,
          regenerability: item.regenerability,
          risk: item.risk,
          impactWarning: item.impactWarning,
          rebuildCost: item.rebuildCost,
          rebuildCostNote: item.rebuildCostNote,
          requiresNetwork: item.requiresNetwork,
          shared: item.shared,
          affectsLoginState: item.affectsLoginState,
          postCleanHint: item.postCleanHint,
          noPathDelete: item.noPathDelete,
        });
      }
    }
    return rows;
  }, [selected, itemById, selectedChildren]);
  const selectedBytes = useMemo(() => selectedItems.reduce((a, i) => a + i.bytes, 0), [selectedItems]);
  const selectedNames = useMemo(() => new Map(selectedItems.map((i) => [i.id, i.displayName])), [selectedItems]);
  // 重建代价等级本地化：low/medium/high 来自规则库固定值域。
  const rebuildLevelLabel = (level?: string) =>
    level === "low" ? t("低") : level === "medium" ? t("中") : level === "high" ? t("高") : (level ?? "");

  /** 执行清理（清单抽屉确认后与免确认路径共用）。 */
  const runCleanNow = async (confirmMeasureOnly = false) => {
    const payload = Array.from(selected).map((id) => ({
      id,
      name: selectedNames.get(id) ?? id,
    }));
    const reclaimed = await task.runClean(payload, confirmMeasureOnly);
    clear();
    // 清理后的撤销条：文件进入废纸篓，因此撤销是真实的。
    if (reclaimed > 0) setUndoToast(true);
  };

  /**
   * 清理入口：按设置「清理确认策略」决定是否先弹出清单（DESIGN §3.3）。
   * always：每次都弹清单；non-regenerable：全部可再生时直接清理；
   * never：safe / regret 直接清理，其余仍弹清单。
   */
  const requestClean = () => {
    if (selectedItems.length === 0) return;
    const policy = useSettingsStore.getState().settings.confirmPolicy;
    // 永久删除永远二次确认（DESIGN §3.3），不受确认策略影响。
    const permanent = useSettingsStore.getState().settings.defaultMethod === "permanent";
    const noConfirm =
      selectedItems.length > 0 &&
      !permanent &&
      !selectedItems.some((i) => i.risk === "measure_only") &&

      (policy === "never"
        ? selectedItems.every((i) => i.risk === "safe" || i.risk === "regret")
        : policy === "non-regenerable"
          ? selectedItems.every((i) => i.regenerability === "regenerable")
          : false);
    if (noConfirm) void runCleanNow();
    else setDrawerOpen(true);
  };
  requestCleanRef.current = requestClean;

  return (
    <div className="flex h-full">
      <StartupSplash ready={settingsLoaded} />
      <Sidebar
        view={view}
        onNavigate={setView}
        collapsed={!sidebarOpen}
        onCollapse={() => setSidebarOpen(false)}
        onExpand={() => setSidebarOpen(true)}
        onOpenSettings={() => setSettingsOpen(true)}
        onOpenAbout={() => setAboutOpen(true)}
        onOpenCommunity={() => setCommunityOpen(true)}
        headerScanLabel={headerScan ? tHook(headerScan.labelKey) : undefined}
        headerScanPercent={headerScan?.percent ?? null}
        onShowScan={() => {
          if (!headerScan) return;
          setView(headerScan.origin);
          if (headerScan.kind === "cleanup") setScanBackground(false);
        }}
      />

      <div className="flex min-w-0 flex-1 flex-col">
        <TopBar
          theme={theme}
          onToggleTheme={toggle}
          lang={lang}
          onToggleLang={() => useSettingsStore.getState().update("language", lang === "zh" ? "en" : "zh-CN")}
          onCheckUpdate={openUpdate}
          onOpenWebsite={() => openExternal(OFFICIAL_SITE_URL)}
          onOpenGuide={() => setGuideOpen(true)}
          updateAvailable={updateAvailable}
          onOpenChat={() => setView({ name: "aichat" })}
        />

        <PageShell
          notice={
            view.name === "dashboard" && scanCoverage && scanCoverage.skippedCount > 0
              ? <ScanCoverageNotice
                  coverage={scanCoverage}
                  onOpenSettings={() => {
                    setSettingsSection("security");
                    setSettingsOpen(true);
                  }}
                  onAppendPaths={(paths) => {
                    const store = useSettingsStore.getState();
                    const current = store.settings.allowCleanupPaths ?? [];
                    const next = Array.from(new Set([...current, ...paths]));
                    const added = next.length - current.length;
                    store.update("allowCleanupPaths", next);
                    showToast(
                      added > 0
                        ? t("已追加 {n} 条路径到可清理白名单", { n: added })
                        : t("没有可追加的排除路径"),
                      added > 0 ? "success" : "info",
                    );
                  }}
                />
              : undefined
          }
        >
          <RecoveryNotice />
          {/* 视图保活：访问过的视图保留实例，切换菜单不卸载、不自动重扫。
              每个视图独立 Suspense，避免某个 chunk 未就绪时整块内容闪白。 */}
          <Suspense fallback={null}>
            {keptViews.current.map((name) => {
              const active = view.name === name;
              return (
                <Suspense key={name} fallback={null}>
                  {/* 非当前视图移到视口外、零尺寸且不可见：内容区始终只保留
                      一个视图的卡片，避免多个视图卡片堆叠成「多层」。实例仍挂载，
                      扫描结果、筛选与滚动位置不丢。 */}
                  <div
                    aria-hidden={!active}
                    className="flex min-h-0 flex-1 flex-col"
                    style={
                      active
                        ? undefined
                        : {
                            position: "fixed",
                            top: 0,
                            left: "-10000px",
                            width: 0,
                            height: 0,
                            overflow: "hidden",
                            visibility: "hidden",
                            pointerEvents: "none",
                          }
                    }
                  >
                    {renderKeptView(name)}
                  </div>
                </Suspense>
              );
            })}
            {view.name === "source" && source && (
              <SourceDetail
                key="source-live"
                source={source}
                onBack={() => setView({ name: "dashboard" })}
              />
            )}
          </Suspense>

          {/* 选中项浮动栏：扫描概览与明细页共用，有勾选才显示。 */}
          {(view.name === "dashboard" || view.name === "source") && (
            <SelectionBar
              count={selectedItems.length}
              bytes={selectedBytes}
              onContinue={requestClean}
            />
          )}

          {/* 清理中覆盖层：在变暗的视图上显示逐项进度。 */}
          {task.phase === "cleaning" && (
            <div
              role="dialog"
              aria-modal="true"
              aria-label={t("正在清理…")}
              className="absolute inset-0 z-20 flex items-center justify-center bg-black/20 p-6"
            >
              <div className="w-full max-w-md">
                <CleanProgressPanel />
              </div>
            </div>
          )}
        </PageShell>

        {/* 清理结果条（苹果式“撤销”）。文件已移入废纸篓，撤销是真实恢复；永久删除时改为提示且不可撤销。 */}
        {undoToast && task.lastResult && (
          <div className="material border-t border-border px-5 py-2.5">
            <div className="flex items-center justify-between gap-4">
              <button
                type="button"
                onClick={() => setDetailOpen(!detailOpen)}
                className="focus-ring interactive flex flex-1 items-center gap-2 text-left text-sm text-text-secondary"
              >
                {detailOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                {t("已释放")}{" "}
                <span className="tabular font-medium text-text">
                  {formatBytes(task.lastResult.reclaimed)}
                </span>{" "}
                ·{" "}
                {task.lastResult.method === "permanent" || !task.lastResult.undoable
                  ? t("已永久删除，不可恢复")
                  : t("文件已移到废纸篓")}
                {task.items.some((i) => i.state === "failed" || i.state === "skipped") && (
                  <span className="text-2xs text-text-muted">
                    （{t("含")}{" "}
                    {
                      task.items.filter((i) => i.state === "failed" || i.state === "skipped").length
                    }{" "}
                    {t("项未成功")}）
                  </span>
                )}
              </button>
              <div className="flex items-center gap-2">
                {task.lastResult.method === "permanent" || !task.lastResult.undoable ? (
                  <button
                    type="button"
                    onClick={() => setUndoToast(false)}
                    aria-label={t("关闭")}
                    className="focus-ring interactive rounded-sm p-1 text-text-muted hover:text-text"
                  >
                    <X size={14} />
                  </button>
                ) : (
                  <>
                    <Button
                      variant="secondary"
                      size="sm"
                      disabled={task.undoing}
                      onClick={async () => {
                        const ok = await task.undoLast();
                        setUndoToast(!ok);
                      }}
                    >
                      {task.undoing ? t("恢复中…") : t("撤销")}
                    </Button>
                    <button
                      type="button"
                      onClick={() => setUndoToast(false)}
                      aria-label={t("关闭")}
                      className="focus-ring interactive rounded-sm p-1 text-text-muted hover:text-text"
                    >
                      <X size={14} />
                    </button>
                  </>
                )}
              </div>
            </div>

            {/* 展开的逐项结果。 */}
            {detailOpen && (
              <div ref={undoListRef} className="scroll-fade mt-2 max-h-48 space-y-1 overflow-auto border-t border-border pt-2">
                {task.items.map((it) => (
                  <div key={it.ruleId} className="flex items-center gap-2.5 text-sm">
                    {it.state === "deleted" && <Check size={13} className="text-regenerable" />}
                    {it.state === "skipped" && <SkipForward size={13} className="text-text-muted" />}
                    {it.state === "failed" && <X size={13} className="text-destructive" />}
                    {it.state === "cleaning" && <Loader2 size={13} className="animate-spin text-accent" />}
                    <span className="flex-1 truncate text-text-secondary">{it.name}</span>
                    <span
                      className={`text-2xs ${
                        it.state === "deleted"
                          ? "text-regenerable"
                          : it.state === "failed"
                            ? "text-destructive"
                            : "text-text-muted"
                      }`}
                    >
                      {it.state === "deleted"
                        ? t("已删除")
                        : it.state === "skipped"
                          ? t("已跳过")
                          : it.state === "failed"
                            ? t("失败")
                            : t("处理中")}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
      <Modal open={permissionPrompt} onClose={dismissPermissionPrompt} label={t("检查完全磁盘访问权限")} width={560}>
        <div className="pr-6">
          <h2 className="text-lg font-semibold">{t("检查完全磁盘访问权限")}</h2>
          <p className="mt-2 text-sm text-text-secondary">
            {t("部分受保护的应用数据无法读取，已先跳过扫描。授权后重新扫描即可补全结果。")}
          </p>
          <div className="mt-4 rounded-lg border border-border bg-surface-2 px-3 py-2 text-sm text-text-secondary">
            {t("已跳过")} <span className="tabular font-medium text-text">{permissionPaths.toLocaleString()}</span> {t("处需要权限的路径")}
          </div>
          <div className="mt-5 flex justify-end gap-2">
            <Button variant="secondary" onClick={dismissPermissionPrompt}>{t("暂时跳过")}</Button>
            <Button variant="primary" onClick={() => void openPermissionSettings()}>{t("打开完全磁盘访问设置")}</Button>
          </div>
        </div>
      </Modal>

      <UpdateDialog />

      {/* 扫描失败弹窗：带快捷设置入口，避免错误只藏在空态里。 */}
      <Modal open={!!scanError} onClose={clearScanError} label={t("扫描失败")} width={420}>
        <h2 className="mb-2 pr-6 text-lg font-semibold">{t("扫描失败")}</h2>
        <p className="mb-2 break-words text-sm text-text-secondary">{scanError}</p>
        <p className="mb-5 text-xs text-text-muted">{t("请检查扫描范围与分类设置后重试。")}</p>
        <div className="flex flex-wrap justify-end gap-2">
          <Button variant="secondary" onClick={() => { useSettingsStore.getState().reset(); clearScanError(); }}>
            {t("恢复默认")}
          </Button>
          <Button variant="secondary" onClick={() => { clearScanError(); setSettingsOpen(true); }}>
            {t("打开设置")}
          </Button>
          <Button variant="primary" icon={RefreshCw} onClick={() => { clearScanError(); void startScan(); }}>
            {t("重试")}
          </Button>
        </div>
      </Modal>

      {/* 设置模态弹窗：居中 + 背景虚化（§5.2）。 */}
      <SettingsModal open={settingsOpen} onClose={() => { setSettingsOpen(false); setSettingsSection("general"); }}>
        <Suspense fallback={null}>
          <SettingsView initialSection={settingsSection} />
        </Suspense>
      </SettingsModal>

      <AboutModal open={aboutOpen} onClose={() => setAboutOpen(false)} />
      <CommunityModal open={communityOpen} onClose={() => setCommunityOpen(false)} />
      <GuideModal open={guideOpen} onClose={() => setGuideOpen(false)} />

      <Modal
        open={measurePending !== null}
        onClose={() => setMeasurePending(null)}
        label={t("确认勾选仅测量项")}
        width={480}
        dismissible={task.phase !== "cleaning"}
        initialFocusSelector="[data-safe-cancel]"
      >
        <h2 className="text-lg font-semibold">{t("确认勾选仅测量项")}</h2>
        <p className="mt-3 text-sm text-text-muted">
          {measurePending?.allNoPathDelete
            ? t("该系统级位置禁止按路径删除，请通过官方命令清理。")
            : t("勾选的模型权重或共享缓存可能破坏工具的 digest 索引，或移除仍被其他工具引用的模型。")}
        </p>
        {measurePending && measurePending.labels.length > 0 && (
          <ul className="mt-2 max-h-32 space-y-1 overflow-y-auto rounded-lg bg-surface-2 px-3 py-2 text-xs text-text-secondary">
            {measurePending.labels.map((label) => (
              <li key={label} className="truncate">· {label}</li>
            ))}
          </ul>
        )}
        <p className="mt-2 text-sm text-text-muted">
          {measurePending?.allNoPathDelete
            ? t("详情面板提供官方命令，可复制后自行在终端执行。")
            : t("确认后才会加入清理清单；文件会先移入回收站，可在清理历史中撤销。")}
        </p>
        <div className="mt-5 flex justify-end gap-2">
          <Button data-safe-cancel variant="secondary" onClick={() => setMeasurePending(null)}>
            {t("取消")}
          </Button>
          {measurePending && !measurePending.allNoPathDelete && (
            <Button
              variant="danger"
              onClick={() => {
                const keys = measurePending.keys;
                keys.forEach((k) => confirmedMeasureKeys.current.add(k));
                const next = new Set(useSelectionStore.getState().selected);
                keys.forEach((k) => next.add(k));
                useSelectionStore.setState({ selected: next });
                setMeasurePending(null);
              }}
            >
              {t("我已知晓，确认勾选")}
            </Button>
          )}
        </div>
      </Modal>

      <Drawer
        open={drawerOpen}
        onClose={() => setDrawerOpen(false)}
        title={t("清理清单")}
        dismissible={task.phase !== "cleaning"}
        initialFocusSelector="[data-safe-cancel]"
      >
        <div className="mb-4 text-sm">
          {t("共")} <span className="tabular">{selectedItems.length}</span> {t("项")} ·{" "}
          <span className="tabular font-medium">{formatBytes(selectedBytes)}</span>
        </div>

        {selectedItems.map((item) => (
          <div key={item.id} className="card mb-2 p-3">
            <div className="flex items-center justify-between gap-2">
              <span className="min-w-0 truncate text-sm">{item.displayName}</span>
              <span className="flex shrink-0 items-center gap-1.5">
                <SizeText bytes={item.bytes} />
                {item.rebuildCost && (
                  <Hint content={item.rebuildCostNote || undefined}><span
                    className="rounded-full bg-surface-2 px-1.5 py-0.5 text-2xs text-text-secondary"
                  >
                    {t("重建代价：{level}", { level: rebuildLevelLabel(item.rebuildCost) })}
                  </span></Hint>
                )}
              </span>
            </div>
            <div className="mt-1.5 flex items-center gap-1.5">
              <TypePill value={item.kind} />
              <RegenerabilityPill value={item.regenerability} />
            </div>
            {(item.rebuildCostNote || item.requiresNetwork || item.shared || item.affectsLoginState || item.postCleanHint || item.impactWarning) && (
              <div className="mt-2 space-y-0.5 rounded-md bg-muted/50 px-2 py-1.5 text-xs text-muted-foreground">
                {item.rebuildCostNote && <div>{t("重建代价说明：{note}", { note: item.rebuildCostNote })}</div>}
                {item.requiresNetwork && <div>{t("需联网重建")}</div>}
                {item.shared && <div>{t("与其他工具共享，实际释放空间可能小于显示值")}</div>}
                {item.affectsLoginState && <div>{t("可能影响登录态")}</div>}
                {item.postCleanHint && <div>{t("重建提示：{hint}", { hint: item.postCleanHint })}</div>}
                {item.impactWarning && <div>{t("清理后果：{warning}", { warning: item.impactWarning })}</div>}
              </div>
            )}
          </div>
        ))}

        {selectedItems.some((i) => i.regenerability !== "regenerable") && (
          <div className="mt-3 rounded-lg border border-destructive/30 bg-destructive-soft p-3 text-xs text-destructive">
            {t("清单中包含需重新下载或不可恢复的项目，请逐项确认后再继续。")}
          </div>
        )}

        <div className="mt-4 flex justify-end gap-2">
          <Button data-safe-cancel variant="secondary" onClick={() => setDrawerOpen(false)}>
            {t("取消")}
          </Button>
          <Button
            variant="danger"
            onClick={() => {
              // 勾选时已做过风险确认；这里把标志传给后端闸门即可。
              void runCleanNow(selectedItems.some((i) => i.risk === "measure_only"));
            }}
          >
            {t("确认清理")}
          </Button>
        </div>
      </Drawer>

      <CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} items={commandItems} />

      <Toast />
    </div>
  );
}

export default App;
