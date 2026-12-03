import { useId } from "react";

export type BrandMarkVariant = "static" | "breathe" | "sweep";

/**
 * CachePal 品牌标识：C 字连形 + 负空间层叠存储块 + 开口火花。
 * 几何与 brand/cachepal-mark.svg / brand/logo-preview.html 一致。
 * - static  应用图标、favicon 等静态场景
 * - breathe 空闲 / 侧栏 / 空状态，C 弧轻微摆动、块条缓慢渐隐
 * - sweep   扫描 / 清理进行中，块条被刷走后复位，火花弹出
 */
export function BrandMark({
  variant = "static",
  size = 64,
  className = "",
  title,
}: {
  variant?: BrandMarkVariant;
  size?: number;
  className?: string;
  title?: string;
}) {
  const gradientId = `brand-mark-${useId().replace(/:/g, "")}`;
  const cls = ["brand-mark", variant !== "static" && `brand-mark--${variant}`, className]
    .filter(Boolean)
    .join(" ");

  return (
    <svg
      viewBox="0 0 512 512"
      className={cls}
      style={{ width: size, height: size, flexShrink: 0 }}
      role={title ? "img" : undefined}
      aria-label={title}
      aria-hidden={title ? undefined : true}
    >
      <defs>
        <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#f59a3e" />
          <stop offset="1" stopColor="#e8720c" />
        </linearGradient>
      </defs>
      <rect width="512" height="512" rx="112" fill={`url(#${gradientId})`} />
      <path
        className="brand-mark-arc"
        d="M 346 363.3 A 140 140 0 1 1 346 148.7"
        fill="none"
        stroke="#fff"
        strokeWidth="72"
        strokeLinecap="round"
      />
      <rect className="brand-mark-block brand-mark-block-1" x="181" y="196" width="150" height="28" rx="14" fill="#fff" />
      <rect className="brand-mark-block brand-mark-block-2" x="197" y="242" width="118" height="28" rx="14" fill="#fff" opacity=".62" />
      <rect className="brand-mark-block brand-mark-block-3" x="213" y="288" width="86" height="28" rx="14" fill="#fff" opacity=".32" />
      <path
        className="brand-mark-spark"
        d="M 398 226 C 402 246 406 250 426 256 C 406 262 402 266 398 286 C 394 266 390 262 370 256 C 390 250 394 246 398 226 Z"
        fill="#fff"
      />
    </svg>
  );
}
