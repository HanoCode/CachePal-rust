import { forwardRef, type ButtonHTMLAttributes } from "react";
import type { LucideIcon } from "lucide-react";

type Variant = "primary" | "secondary" | "danger" | "ghost";
type Size = "sm" | "md";

/**
 * Unified button. All buttons share height (--control-h), radius, type and
 * focus ring. Icon + label gap is fixed. Variant controls color only.
 *
 * Primary follows the SkillHub brand blue with a soft shadow; secondary is a
 * white card-style button with hairline border.
 */
export const Button = forwardRef<
  HTMLButtonElement,
  ButtonHTMLAttributes<HTMLButtonElement> & {
    variant?: Variant;
    size?: Size;
    icon?: LucideIcon;
    iconRight?: LucideIcon;
    spinning?: boolean;
  }
>(function Button({
  variant = "secondary",
  size = "md",
  icon: Icon,
  iconRight: IconRight,
  spinning = false,
  children,
  className = "",
  ...rest
}, ref) {
  const variants: Record<Variant, string> = {
    primary:
      "bg-accent text-white hover:bg-accent-hover shadow-sm shadow-accent/25",
    secondary:
      "bg-surface border border-border text-text hover:bg-surface-2 shadow-sm",
    danger:
      "border border-destructive/30 text-destructive hover:bg-destructive-soft",
    ghost: "text-text-secondary hover:bg-surface-2 hover:text-text",
  };
  const sizes: Record<Size, string> = {
    sm: "h-[var(--control-h)] px-2.5 text-2xs",
    md: "h-[var(--control-h)] px-3 text-sm",
  };
  return (
    <button
      ref={ref}
      type="button"
      className={`icon-tilt focus-ring interactive inline-flex items-center justify-center gap-1.5 rounded-lg font-medium disabled:opacity-40 disabled:pointer-events-none ${variants[variant]} ${sizes[size]} ${className}`}
      {...rest}
    >
      {Icon && <Icon size={14} className={spinning ? "animate-spin" : ""} />}
      {children}
      {IconRight && <IconRight size={14} className={spinning ? "animate-spin" : ""} />}
    </button>
  );
});
