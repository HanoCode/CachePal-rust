import type { LucideIcon } from "lucide-react";
import { BrandMark } from "@/components/BrandMark";
import { Button } from "@/components/Button";

/**
 * 缓存汇总页统一空状态：品牌标识 + 标题 + 说明 + 单个主操作。
 * scanning 用呼吸动效；filtered 用传入图标（漏斗）替代品牌标记。
 */
export function EmptyState({
  title,
  description,
  actionLabel,
  onAction,
  variant = "default",
  icon: Icon,
  actionIcon: ActionIcon,
}: {
  title: string;
  description: string;
  actionLabel: string;
  onAction: () => void;
  variant?: "default" | "scanning" | "filtered";
  icon?: LucideIcon;
  actionIcon?: LucideIcon;
}) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center p-6">
      <div className="card flex w-full max-w-lg flex-col items-center gap-4 p-8 text-center">
        {variant === "filtered" && Icon ? (
          <div className="flex h-24 w-24 items-center justify-center rounded-xl border border-border bg-accent-soft text-accent">
            <Icon size={20} />
          </div>
        ) : (
          <BrandMark variant={variant === "scanning" ? "breathe" : "static"} size={96} />
        )}
        <h2 className="text-lg font-semibold">{title}</h2>
        <p className="text-sm leading-normal text-text-secondary">{description}</p>
        <Button variant="primary" icon={ActionIcon} onClick={onAction}>
          {actionLabel}
        </Button>
      </div>
    </div>
  );
}
