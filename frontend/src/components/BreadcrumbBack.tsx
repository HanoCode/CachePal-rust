import type { ReactNode } from "react";
import { ArrowLeft, ChevronRight } from "lucide-react";
import { useT } from "@/lib/i18n";
import { Hint } from "@/components/Hint";

/**
 * 内页面包屑：← 父级 › 当前项 [图标]，整条可点击返回父级。
 * 基准为 AI 工具详情页（AiHubView）的同款交互；深度清理与工具页详情抽屉共用。
 */
export function BreadcrumbBack({
  parent,
  current,
  onBack,
  icon,
  size = 13,
  className = "",
}: {
  parent: string;
  current: string;
  onBack: () => void;
  icon?: ReactNode;
  size?: number;
  className?: string;
}) {
  const t = useT();
  return (
    <Hint content={t("返回") + parent}><button
      type="button"
      onClick={onBack}
      aria-label={t("返回") + parent}
      className={`focus-ring interactive inline-flex min-w-0 items-center gap-1.5 rounded-lg text-xs text-text-secondary hover:text-accent ${className}`}
    >
      <ArrowLeft size={size} className="shrink-0" />
      <span className="truncate hover:underline">{parent}</span>
      <ChevronRight size={size - 1} className="shrink-0 text-text-muted" />
      <span className="truncate font-medium text-text">{current}</span>
      {icon}
    </button></Hint>
  );
}
