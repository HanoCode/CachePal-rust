import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown, FolderPlus, HardDrive, ScanSearch, X, type LucideIcon } from "lucide-react";
import { Hint } from "@/components/Hint";

/** 扫描模式：范围不同，但都走完整遍历管线（对齐 mangodisk 的扫描范围语义）。 */
export type FileScanMode = "standard" | "volumes" | "custom";

/**
 * 工具页空态插画。颜色全部取主题 token，深色模式自动适配。
 * large/duplicates 复用文件扫描插画；projects/disk 为项目缓存与磁盘分析定制；
 * changes 为空间对比；registry 为注册表清理的无残留结果；tool 为通用工具页空态。
 */
export type IntroArtKind = "large" | "duplicates" | "projects" | "disk" | "changes" | "registry" | "tool";

export function IntroArt({ kind }: { kind: IntroArtKind }) {
  return (
    <svg viewBox="0 0 200 150" className="h-[150px] w-[200px]" aria-hidden="true">
      <ellipse cx="100" cy="76" rx="72" ry="60" fill="var(--accent-soft)" opacity="0.7" />
      <path d="M32 48h10M37 43v10" stroke="var(--accent)" strokeOpacity="0.35" strokeWidth="2" strokeLinecap="round" />
      <path d="M160 38h8M164 34v8" stroke="var(--accent)" strokeOpacity="0.35" strokeWidth="2" strokeLinecap="round" />
      <circle cx="40" cy="100" r="2.5" fill="var(--accent)" opacity="0.4" />
      <circle cx="160" cy="108" r="3" fill="var(--accent)" opacity="0.35" />

      {kind === "projects" ? (
        <>
          {/* 文件夹 + git 分支：构建缓存按项目组织，读取只读 git 状态 */}
          <path d="M48 56a9 9 0 0 1 9-9h30l11 13h45a9 9 0 0 1 9 9v56a9 9 0 0 1-9 9H57a9 9 0 0 1-9-9z" fill="var(--accent-soft)" stroke="var(--accent)" strokeOpacity="0.4" strokeWidth="2" />
          <path d="M57 47h29l11 13" fill="none" stroke="var(--accent)" strokeOpacity="0.4" strokeWidth="2" />
          <path d="M76 82v26M76 90h22M98 82v26" fill="none" stroke="var(--accent)" strokeOpacity="0.6" strokeWidth="2" strokeLinecap="round" />
          <circle cx="76" cy="78" r="4" fill="var(--surface)" stroke="var(--accent)" strokeWidth="2" />
          <circle cx="76" cy="110" r="4" fill="var(--surface)" stroke="var(--accent)" strokeWidth="2" />
          <circle cx="98" cy="78" r="4" fill="var(--surface)" stroke="var(--accent)" strokeWidth="2" />
          <circle cx="98" cy="110" r="4" fill="var(--surface)" stroke="var(--accent)" strokeWidth="2" />
          <rect x="120" y="96" width="38" height="38" rx="12" fill="var(--accent)" />
          <path d="M131 108l5-5 5 5M136 103v14" fill="none" stroke="white" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
        </>
      ) : kind === "disk" ? (
        <>
          {/* 磁盘 + 环形分布：空间去哪了一目了然 */}
          <circle cx="100" cy="78" r="42" fill="var(--accent-soft)" stroke="var(--accent)" strokeOpacity="0.4" strokeWidth="2" />
          <path d="M100 78V36a42 42 0 0 1 36.4 21z" fill="var(--accent)" opacity="0.55" />
          <path d="M100 78l36.4 21A42 42 0 0 1 100 120z" fill="var(--accent)" opacity="0.3" />
          <circle cx="100" cy="78" r="18" fill="var(--surface)" stroke="var(--accent)" strokeOpacity="0.5" strokeWidth="2" />
          <circle cx="100" cy="78" r="4" fill="var(--accent)" />
          <rect x="122" y="96" width="38" height="38" rx="12" fill="var(--accent)" />
          <circle cx="137" cy="110" r="6" fill="none" stroke="white" strokeWidth="3" />
          <path d="M141.5 114.5l6 6" stroke="white" strokeWidth="3" strokeLinecap="round" />
        </>
      ) : kind === "registry" ? (
        <>
          {/* 注册表键窗口 + 校验勾：只扫文件关联残留，扫描完成且无残留 */}
          <rect x="44" y="40" width="98" height="82" rx="10" fill="var(--accent-soft)" stroke="var(--accent)" strokeOpacity="0.35" strokeWidth="2" />
          <path d="M44 56h98" stroke="var(--accent)" strokeOpacity="0.3" strokeWidth="2" />
          <circle cx="55" cy="48" r="2.5" fill="var(--accent)" opacity="0.55" />
          <circle cx="64" cy="48" r="2.5" fill="var(--accent)" opacity="0.35" />
          <circle cx="73" cy="48" r="2.5" fill="var(--accent)" opacity="0.25" />
          <rect x="56" y="66" width="9" height="9" rx="2" fill="var(--surface)" stroke="var(--accent)" strokeOpacity="0.5" strokeWidth="1.5" />
          <path d="M72 70.5h44" stroke="var(--accent)" strokeOpacity="0.6" strokeWidth="3" strokeLinecap="round" />
          <path d="M60 75v10h8" fill="none" stroke="var(--accent)" strokeOpacity="0.45" strokeWidth="2" />
          <rect x="68" y="85" width="9" height="9" rx="2" fill="var(--surface)" stroke="var(--accent)" strokeOpacity="0.5" strokeWidth="1.5" />
          <path d="M84 89.5h32" stroke="var(--border-strong)" strokeWidth="3" strokeLinecap="round" opacity="0.5" />
          <rect x="68" y="100" width="9" height="9" rx="2" fill="var(--surface)" stroke="var(--accent)" strokeOpacity="0.5" strokeWidth="1.5" />
          <path d="M84 104.5h24" stroke="var(--border-strong)" strokeWidth="3" strokeLinecap="round" opacity="0.5" />
          <rect x="122" y="96" width="38" height="38" rx="12" fill="var(--accent)" />
          <path d="M133 115l6 6 12-13" fill="none" stroke="white" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
        </>
      ) : kind === "changes" ? (
        <>
          {/* 前后两次快照卡片 + 对比箭头：同一路径至少分析两次才能比较 */}
          <g transform="rotate(-6 68 78)">
            <rect x="34" y="42" width="58" height="76" rx="10" fill="var(--accent-soft)" stroke="var(--accent)" strokeOpacity="0.35" strokeWidth="2" />
            <path d="M46 58h34M46 66h20" stroke="var(--accent)" strokeOpacity="0.45" strokeWidth="3" strokeLinecap="round" />
            <rect x="46" y="78" width="34" height="28" rx="4" fill="var(--surface)" stroke="var(--border)" />
            <path d="M46 97l9-8 7 6 6-5 12 10" fill="none" stroke="var(--accent)" strokeOpacity="0.6" strokeWidth="2" />
          </g>
          <g transform="rotate(5 132 78)">
            <rect x="108" y="42" width="58" height="76" rx="10" fill="var(--surface)" stroke="var(--border)" strokeWidth="2" />
            <path d="M120 58h34M120 66h20" stroke="var(--border-strong)" strokeOpacity="0.5" strokeWidth="3" strokeLinecap="round" />
            <rect x="120" y="78" width="34" height="28" rx="4" fill="var(--accent-soft)" />
            <path d="M120 99l9-11 7 7 6-8 12 12" fill="none" stroke="var(--accent)" strokeOpacity="0.65" strokeWidth="2" />
          </g>
          <path d="M94 80h12m-4-4 4 4-4 4" fill="none" stroke="var(--accent)" strokeOpacity="0.8" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" />
          <rect x="122" y="96" width="38" height="38" rx="12" fill="var(--accent)" />
          <path d="M132 121l6-7 5 4 7-9" fill="none" stroke="white" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
          <path d="M144 109h6v6" fill="none" stroke="white" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
        </>
      ) : kind === "tool" ? (
        <>
          {/* 通用工具页空态：空清单卡片 + 校验徽章，表示扫描完成且无结果 */}
          <rect x="44" y="40" width="100" height="84" rx="12" fill="var(--accent-soft)" stroke="var(--accent)" strokeOpacity="0.35" strokeWidth="2" />
          <path d="M44 58h100" stroke="var(--accent)" strokeOpacity="0.3" strokeWidth="2" />
          <circle cx="55" cy="49" r="2.5" fill="var(--accent)" opacity="0.55" />
          <circle cx="64" cy="49" r="2.5" fill="var(--accent)" opacity="0.35" />
          <circle cx="73" cy="49" r="2.5" fill="var(--accent)" opacity="0.25" />
          <rect x="58" y="70" width="72" height="10" rx="5" fill="var(--surface)" stroke="var(--border)" />
          <rect x="58" y="88" width="56" height="10" rx="5" fill="var(--surface)" stroke="var(--border)" />
          <rect x="58" y="106" width="38" height="10" rx="5" fill="var(--surface)" stroke="var(--border)" />
          <rect x="122" y="96" width="38" height="38" rx="12" fill="var(--accent)" />
          <path d="M133 115l6 6 12-13" fill="none" stroke="white" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
        </>
      ) : kind === "duplicates" ? (
        <>
          <g transform="rotate(-8 76 76)">
            <rect x="43" y="34" width="72" height="88" rx="10" fill="var(--accent-soft)" stroke="var(--accent)" strokeOpacity="0.35" strokeWidth="2" />
            <rect x="54" y="48" width="50" height="30" rx="5" fill="var(--surface)" stroke="var(--border)" />
            <path d="M58 72l12-11 9 8 8-7 11 10" fill="none" stroke="var(--accent)" strokeOpacity="0.6" strokeWidth="2" />
            <path d="M55 88h48M55 97h34" stroke="var(--border-strong)" strokeWidth="3" strokeLinecap="round" opacity="0.45" />
          </g>
          <g transform="rotate(7 124 76)">
            <rect x="86" y="30" width="72" height="88" rx="10" fill="var(--surface)" stroke="var(--border)" strokeWidth="2" />
            <rect x="97" y="45" width="50" height="30" rx="5" fill="var(--accent-soft)" />
            <path d="M101 69l12-11 9 8 8-7 11 10" fill="none" stroke="var(--accent)" strokeOpacity="0.6" strokeWidth="2" />
            <path d="M98 85h48M98 94h34" stroke="var(--border-strong)" strokeWidth="3" strokeLinecap="round" opacity="0.45" />
          </g>
          <rect x="81" y="91" width="40" height="34" rx="11" fill="var(--accent)" />
          <path d="M93 103h16M93 112h16" stroke="white" strokeWidth="3.5" strokeLinecap="round" />
        </>
      ) : (
        <>
          <path d="M57 47a9 9 0 0 1 9-9h41l24 24v69a9 9 0 0 1-9 9H66a9 9 0 0 1-9-9z" fill="var(--accent-soft)" stroke="var(--accent)" strokeOpacity="0.35" strokeWidth="2" />
          <path d="M68 42h31l14 14h-9a9 9 0 0 1-9-9z" fill="var(--surface)" stroke="var(--accent)" strokeOpacity="0.35" />
          <rect x="79" y="68" width="48" height="34" rx="5" fill="var(--surface)" stroke="var(--border)" />
          <path d="M84 95l12-12 9 8 8-7 9 11" fill="none" stroke="var(--accent)" strokeOpacity="0.65" strokeWidth="2" />
          <circle cx="91" cy="77" r="3" fill="var(--accent)" opacity="0.55" />
          <path d="M80 112h46M80 121h28" stroke="var(--border-strong)" strokeWidth="3" strokeLinecap="round" opacity="0.45" />
          <rect x="119" y="96" width="36" height="36" rx="12" fill="var(--accent)" />
          <path d="M132 117l9-9m0 0h-7m7 0v7M135 111l-9 9m0 0h7m-7 0v-7" fill="none" stroke="white" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
        </>
      )}
    </svg>
  );
}

/**
 * 标准/选择磁盘/自定义清理分裂按钮。菜单项直接发起对应模式的扫描流程；
 * Portal 到 body 避免被滚动区裁切，样式走语义 token 以适配深浅主题。
 * 深度清理页头部复用：primaryLabel 改为「重新扫描」，variant 走描边样式。
 */
export function ScanModeButton({
  mode,
  onSelect,
  onScan,
  t,
  primaryLabel,
  variant = "accent",
  disabled = false,
  descriptions,
}: {
  mode: FileScanMode;
  onSelect: (mode: FileScanMode) => void;
  onScan: () => void;
  t: (key: string) => string;
  /** 主按钮文案；默认「开始扫描」，结果页重扫时可传「重新扫描」。 */
  primaryLabel?: string;
  /** accent = 实心品牌色（空态页）；outline = 白底描边（页头，与 secondary Button 同款）。 */
  variant?: "accent" | "outline";
  disabled?: boolean;
  /** 三种模式的说明文案（传原始 key，由本组件统一 t()）。非文件清理页可覆盖语义。 */
  descriptions?: Partial<Record<FileScanMode, string>>;
}) {
  const modes: { value: FileScanMode; icon: LucideIcon; label: string; description: string }[] = [
    { value: "standard", icon: ScanSearch, label: t("标准扫描"), description: t(descriptions?.standard ?? "检查当前用户目录中的大文件和开发产物") },
    { value: "volumes", icon: HardDrive, label: t("选择磁盘"), description: t(descriptions?.volumes ?? "在其他磁盘中查找更多开发文件") },
    { value: "custom", icon: FolderPlus, label: t("自定义清理"), description: t(descriptions?.custom ?? "按规则指定目录、文件名、大小与修改时间扫描") },
  ];
  const variantClass =
    variant === "accent"
      ? "bg-accent text-white shadow-sm shadow-accent/25 hover:bg-accent-hover"
      : "bg-surface border border-border text-text shadow-sm hover:bg-surface-2";

  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{ top: number; left: number } | null>(null);

  useLayoutEffect(() => {
    if (!open) {
      setPosition(null);
      return;
    }
    const btn = buttonRef.current;
    const menu = menuRef.current;
    if (!btn || !menu) return;
    const r = btn.getBoundingClientRect();
    const gap = 8;
    const margin = 8;
    const below = r.bottom + gap + menu.offsetHeight + margin <= window.innerHeight;
    const left = Math.max(margin, Math.min(r.right - menu.offsetWidth, window.innerWidth - menu.offsetWidth - margin));
    setPosition({ top: below ? r.bottom + gap : Math.max(margin, r.top - gap - menu.offsetHeight), left });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (!wrapRef.current?.contains(target) && !menuRef.current?.contains(target)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const selectMode = (next: FileScanMode) => {
    onSelect(next);
    setOpen(false);
  };

  // outline（页头）走紧凑尺寸：高度对齐 --control-h，菜单收窄；accent（空态页）保持大尺寸。
  const compact = variant === "outline";
  const heightClass = compact ? "h-[var(--control-h)]" : "h-10";
  const primarySizeClass = compact ? "px-3 text-xs" : "px-5 text-sm";

  return (
    <div className="relative inline-flex" ref={wrapRef}>
      <button
        type="button"
        onClick={onScan}
        disabled={disabled}
        className={`focus-ring interactive ${heightClass} rounded-l-lg ${primarySizeClass} font-medium disabled:pointer-events-none disabled:opacity-40 ${variantClass}`}
      >
        {primaryLabel ?? t("开始扫描")}
      </button>
      <button
        ref={buttonRef}
        type="button"
        aria-label={t("扫描模式")}
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={disabled}
        onClick={() => setOpen((v) => !v)}
        className={`focus-ring interactive inline-flex ${heightClass} ${compact ? "w-8" : "w-10"} items-center justify-center rounded-r-lg border-l border-white/30 disabled:pointer-events-none disabled:opacity-40 ${variantClass} ${
          variant === "outline" ? "border-l-border border-white/0" : ""
        }`}
      >
        <ChevronDown size={compact ? 14 : 16} />
      </button>
      {open &&
        createPortal(
          <div
            ref={menuRef}
            role="menu"
            className={`dialog-surface fixed z-[60] border border-border bg-surface ${
              compact ? "w-[300px] rounded-xl p-1.5" : "w-[350px] rounded-2xl p-2"
            }`}
            style={{ boxShadow: "var(--shadow-pop)", top: position?.top ?? -9999, left: position?.left ?? -9999 }}
          >
            {modes.map(({ value, icon: Icon, label, description }) => (
              <button
                key={value}
                type="button"
                role="menuitem"
                onClick={() => selectMode(value)}
                className={`flex w-full items-start text-left hover:bg-surface-2 ${
                  compact ? "gap-2.5 rounded-lg px-2.5 py-2" : "gap-3 rounded-xl px-3 py-3"
                } ${mode === value ? "bg-accent-soft" : ""}`}
              >
                <Icon size={compact ? 16 : 20} className="mt-0.5 shrink-0 text-text" />
                <span className="min-w-0">
                  <span className={`block font-semibold text-text ${compact ? "text-xs" : "text-sm"}`}>{label}</span>
                  <span className={`block leading-relaxed text-text-secondary ${compact ? "mt-0.5 text-2xs" : "mt-1 text-xs"}`}>{description}</span>
                </span>
              </button>
            ))}
          </div>,
          document.body,
        )}
    </div>
  );
}

/**
 * 顶部扫描位置控件：默认「用户的磁盘」（roots 为空），下拉两项切换——
 * 用户的磁盘 / 选择目录；仅当用户选过目录后才显示所选目录（可移除，移除完回到磁盘）。
 */
export function ScanLocationPicker({
  roots,
  onAdd,
  onRemove,
  onClear,
  t,
}: {
  roots: string[];
  onAdd: () => void;
  onRemove: (path: string) => void;
  onClear: () => void;
  t: (key: string) => string;
}) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{ top: number; left: number } | null>(null);

  useLayoutEffect(() => {
    if (!open) {
      setPosition(null);
      return;
    }
    const btn = buttonRef.current;
    const menu = menuRef.current;
    if (!btn || !menu) return;
    const r = btn.getBoundingClientRect();
    const gap = 6;
    const margin = 8;
    const below = r.bottom + gap + menu.offsetHeight + margin <= window.innerHeight;
    const left = Math.max(margin, Math.min(r.left, window.innerWidth - menu.offsetWidth - margin));
    setPosition({ top: below ? r.bottom + gap : Math.max(margin, r.top - gap - menu.offsetHeight), left });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (!wrapRef.current?.contains(target) && !menuRef.current?.contains(target)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const label = roots.length === 0
    ? t("用户的磁盘")
    : roots.length === 1
      ? shortPath(roots[0])
      : `${shortPath(roots[0])} +${roots.length - 1}`;

  return (
    <div className="relative" ref={wrapRef}>
      <button
        ref={buttonRef}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className="focus-ring interactive flex h-[var(--control-h)] max-w-[220px] items-center gap-2 rounded-lg border border-border bg-surface px-2.5 text-xs text-text shadow-sm"
      >
        <HardDrive size={14} className="shrink-0 text-text-muted" />
        <span className="truncate">{label}</span>
        <ChevronDown size={14} className="shrink-0 text-text-muted" />
      </button>
      {open &&
        createPortal(
          <div
            ref={menuRef}
            role="menu"
            className="dialog-surface fixed z-[60] w-[280px] rounded-lg border border-border bg-surface p-1.5"
            style={{ boxShadow: "var(--shadow-pop)", top: position?.top ?? -9999, left: position?.left ?? -9999 }}
          >
            {roots.map((root) => (
              <div key={root} className="flex items-center gap-2 rounded-md px-2 py-1.5 hover:bg-surface-2">
                <HardDrive size={14} className="shrink-0 text-text-muted" />
                <Hint content={root}><span className="min-w-0 flex-1 truncate font-mono text-2xs text-text">{root}</span></Hint>
                <button
                  type="button"
                  aria-label={t("移除")}
                  onClick={() => onRemove(root)}
                  className="focus-ring interactive rounded p-1 text-text-muted hover:text-text"
                >
                  <X size={13} />
                </button>
              </div>
            ))}
            {roots.length > 0 && <div className="my-1 h-px bg-border" />}
            <button
              type="button"
              role="menuitemradio"
              aria-checked={roots.length === 0}
              onClick={() => {
                onClear();
                setOpen(false);
              }}
              className="flex w-full items-center gap-2 rounded-md px-2 py-2 text-left text-xs text-text hover:bg-surface-2"
            >
              <HardDrive size={14} className="shrink-0 text-text-muted" />
              <span className="min-w-0 flex-1">{t("用户的磁盘")}</span>
              {roots.length === 0 && <Check size={14} className="shrink-0 text-accent" />}
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setOpen(false);
                onAdd();
              }}
              className="flex w-full items-center gap-2 rounded-md px-2 py-2 text-left text-xs text-text hover:bg-surface-2"
            >
              <FolderPlus size={14} className="shrink-0 text-text-muted" />
              {t("选择目录")}
            </button>
          </div>,
          document.body,
        )}
    </div>
  );
}

/** 路径过长时只展示最后一段；根目录沿用 macOS 的卷标。 */
function shortPath(path: string): string {
  if (path === "/" || path === "") return "Macintosh HD";
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

/**
 * 分析类工具页统一空态骨架：插画 + 大标题 + 说明 + 单个主操作。
 * 大文件/重复文件、项目缓存、磁盘分析共用同一视觉节奏；action 由调用方提供。
 */
export function AnalysisIntro({
  kind,
  title,
  description,
  action,
}: {
  kind: IntroArtKind;
  title: ReactNode;
  description: ReactNode;
  action: ReactNode;
}) {
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center justify-center px-6 py-10 text-center">
      <IntroArt kind={kind} />
      <h2 className="mt-5 text-xl font-medium tracking-tight text-text">{title}</h2>
      <p className="mt-2 max-w-xl text-sm leading-normal text-text-secondary">{description}</p>
      <div className="mt-6">{action}</div>
    </div>
  );
}

/**
 * 工具页统一空态：与分析类页共用插画骨架，自包含垂直居中（不依赖父容器 flex）。
 * 供 ToolPageShell 内容区内的「无数据 / 无结果」占位使用，避免整页只剩一行小字。
 */
export function ToolEmptyState({
  kind = "tool",
  title,
  description,
  action,
}: {
  kind?: IntroArtKind;
  title: ReactNode;
  description?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="flex min-h-[260px] flex-1 flex-col items-center justify-center px-6 py-8 text-center">
      <IntroArt kind={kind} />
      <h2 className="mt-5 text-xl font-medium tracking-tight text-text">{title}</h2>
      {description && <p className="mt-2 max-w-xl text-sm leading-normal text-text-secondary">{description}</p>}
      {action && <div className="mt-6">{action}</div>}
    </div>
  );
}

/**
 * 两个清理页共用的无结果引导：插画 + 标题 + 说明 + 扫描按钮。
 * 主按钮按上次模式重扫；下拉三项分别进入标准/磁盘/自定义扫描流程。
 */
export function FileScanIntro({
  kind,
  title,
  description,
  onScan,
  scanMode,
  onSelectMode,
  t,
}: {
  kind: "large" | "duplicates";
  title: string;
  description: string;
  onScan: () => void;
  scanMode: FileScanMode;
  onSelectMode: (mode: FileScanMode) => void;
  t: (key: string) => string;
}) {
  return (
    <AnalysisIntro
      kind={kind}
      title={title}
      description={description}
      action={<ScanModeButton mode={scanMode} onSelect={onSelectMode} onScan={onScan} t={t} />}
    />
  );
}
