import { useMemo, type ReactNode } from "react";
import { useScrollFade } from "@/lib/useScrollFade";
import {
  Sparkles,
  LayoutDashboard,
  LayoutGrid,
  History,
  Settings2,
  Users,
  Info,
  ChevronRight,
  RefreshCw,
  type LucideIcon,
} from "lucide-react";
import { useT } from "@/lib/i18n";
import { useScanStore } from "@/stores/scanStore";

type Target = "dashboard" | "hub" | "history";

/**
 * 首页：品牌 banner（照参考截图版式，配色走 CachePal 暖橙）+ 功能模块入口。
 * 只做导航，不改任何清理语义——勾选与确认仍在各自页面完成。
 */
export function HomeView({
  onNavigate,
  onStartScan,
  onOpenSettings,
  onOpenCommunity,
  onOpenAbout,
}: {
  onNavigate: (target: Target) => void;
  onStartScan: () => void;
  onOpenSettings: () => void;
  onOpenCommunity: () => void;
  onOpenAbout: () => void;
}) {
  const scrollRef = useScrollFade<HTMLDivElement>();
  const t = useT();
  const scanState = useScanStore((s) => s.state);
  const scanning = scanState === "scanning";

  const items = useMemo(
    () =>
      [
        {
          icon: LayoutDashboard,
          title: t("扫描概览"),
          desc: t("磁盘占用、可回收空间与来源大头，一屏看清"),
          onClick: () => onNavigate("dashboard"),
        },
        {
          icon: LayoutGrid,
          title: t("缓存汇总"),
          desc: t("按来源逐项勾选，查看路径与删除影响"),
          onClick: () => onNavigate("hub"),
        },
        {
          icon: History,
          title: t("清理历史"),
          desc: t("每次释放了多少、哪些被跳过，随时回看"),
          onClick: () => onNavigate("history"),
        },
        {
          icon: Settings2,
          title: t("偏好设置"),
          desc: t("主题、语言、删除方式与确认策略"),
          onClick: onOpenSettings,
        },
        {
          icon: Users,
          title: t("用户社群"),
          desc: t("交流反馈，获取最新使用技巧"),
          onClick: onOpenCommunity,
        },
        {
          icon: Info,
          title: t("关于 CachePal"),
          desc: t("版本信息、技术栈与官网入口"),
          onClick: onOpenAbout,
        },
      ] satisfies { icon: LucideIcon; title: string; desc: string; onClick: () => void }[],
    [t, onNavigate, onOpenSettings, onOpenCommunity, onOpenAbout],
  );

  return (
    <div ref={scrollRef} className="scroll-fade flex-1 overflow-auto p-6">
      {/* 品牌 banner：暖橙渐变（随主题切换），左侧文案 + 右侧三个入口。 */}
      <section
        className="home-rise relative overflow-hidden rounded-[var(--radius-lg)] p-6 text-white shadow-card"
        style={{
          // 纯 accent 橙底上的白字对比约 3:1；混入 black 压深后才达到 AA。
          background:
            "linear-gradient(112deg, color-mix(in srgb, var(--accent) 70%, black) 0%, color-mix(in srgb, var(--accent) 80%, black) 55%, color-mix(in srgb, var(--accent) 86%, black) 100%)",
        }}
      >
        {/* 极淡光斑，纯装饰，不参与交互。 */}
        <div className="pointer-events-none absolute -right-16 -top-24 h-64 w-64 rounded-full bg-white/10 blur-3xl" />
        <div className="pointer-events-none absolute -bottom-28 right-32 h-48 w-48 rounded-full bg-white/[0.07] blur-3xl" />

        <div className="relative flex flex-wrap items-center gap-5">
          <div className="min-w-[260px] flex-1">
            <span className="inline-flex items-center gap-1.5 rounded-full bg-white/20 px-2.5 py-1 text-2xs font-medium tracking-wide">
              <Sparkles size={12} />
              {t("CachePal 缓存管家")}
            </span>
            <h1 className="mt-3 text-lg font-semibold leading-tight tracking-tight">
              {t("看清每一份缓存，精准释放本地空间")}
            </h1>
            <p className="mt-2 max-w-xl text-xs leading-relaxed text-white/90">
              {t("扫描 AI Agent 与开发工具生成的可再生缓存，按风险分级展示；清理前逐项确认，全部经系统废纸篓，可一键撤销。")}
            </p>
          </div>

          {/* 橙底上的按钮走白底 / 描边白字，保证对比度且只有一个实心主操作。 */}
          <div className="flex shrink-0 items-center gap-2">
            <BannerButton primary icon={scanning ? RefreshCw : Sparkles} spinning={scanning} onClick={onStartScan} disabled={scanning}>
              {scanning ? t("扫描中…") : t("开始扫描")}
            </BannerButton>
            <BannerButton icon={LayoutGrid} onClick={() => onNavigate("hub")}>
              {t("缓存汇总")}
            </BannerButton>
            <BannerButton icon={History} onClick={() => onNavigate("history")}>
              {t("清理历史")}
            </BannerButton>
          </div>
        </div>
      </section>

      {/* 功能模块：统一卡片 + 图标 tile + 右箭头，点击进各自页面/弹窗。 */}
      <section className="mt-6">
        <div className="mb-3">
          <h2 className="text-md font-semibold">{t("功能模块")}</h2>
          <p className="mt-0.5 text-2xs text-text-muted">
            {t("从扫描到清理，常用入口一步到位")}
          </p>
        </div>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-3">
          {items.map((item, i) => (
            <ModuleCard key={item.title} icon={item.icon} title={item.title} desc={item.desc} onClick={item.onClick} delay={i * 35} />
          ))}
        </div>
      </section>
    </div>
  );
}

function BannerButton({
  icon: Icon,
  primary = false,
  spinning = false,
  onClick,
  disabled = false,
  children,
}: {
  icon: LucideIcon;
  primary?: boolean;
  spinning?: boolean;
  onClick: () => void;
  disabled?: boolean;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className={`icon-tilt focus-ring interactive inline-flex h-[var(--control-h)] items-center gap-1.5 rounded-lg px-3 text-2xs font-medium disabled:cursor-not-allowed disabled:opacity-60 ${
        primary
          ? "bg-white text-accent-hover shadow-sm hover:bg-white/90"
          : "border border-white/40 bg-white/10 text-white hover:bg-white/20"
      } ${spinning ? "[&_svg]:animate-spin" : ""}`}
      style={{ outlineColor: "white" }}
    >
      <Icon size={14} />
      {children}
    </button>
  );
}

function ModuleCard({
  icon: Icon,
  title,
  desc,
  onClick,
  delay,
}: {
  icon: LucideIcon;
  title: string;
  desc: string;
  onClick: () => void;
  delay: number;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="icon-tilt card card-hover interactive home-rise group flex items-center gap-3 p-4 text-left"
      style={{ animationDelay: `${delay}ms` }}
    >
      <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[var(--radius-sm)] bg-accent-soft text-accent">
        <Icon size={18} />
      </span>
      <span className="min-w-0 flex-1">
        <span className="block text-md font-medium">{title}</span>
        <span className="mt-0.5 block text-2xs text-text-muted">{desc}</span>
      </span>
      <ChevronRight size={16} className="shrink-0 text-text-muted transition-colors duration-[var(--motion-fast)] group-hover:text-accent" />
    </button>
  );
}
