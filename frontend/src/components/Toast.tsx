import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import { Check, AlertCircle, Info } from "lucide-react";
import { useToastStore, type ToastType } from "@/stores/toastStore";

const ICON: Record<ToastType, typeof Check> = {
  success: Check,
  error: AlertCircle,
  info: Info,
};

// 使用语义色的半透明变量，避免与 glass-panel 实色冲突
// bg-regenerable-soft / bg-destructive-soft / bg-accent-soft 已在 tokens.css 声明
const ICON_STYLE: Record<ToastType, string> = {
  success: "bg-regenerable-soft text-regenerable",
  error: "bg-destructive-soft text-destructive",
  info: "bg-accent-soft text-accent",
};

/**
 * 全局轻提示（Toast）：挂在 body 上，层级高于 Modal（z-50）。
 * 内容由 toastStore 驱动，复制成功等一次性反馈走这里。
 * 样式跟随主题 token，自动适配浅色 / 深色。
 */
export function Toast() {
  const message = useToastStore((s) => s.message);
  const type = useToastStore((s) => s.type);
  const Icon = ICON[type];

  return createPortal(
    <AnimatePresence>
      {message ? (
        <motion.div
          key="toast"
          role="status"
          aria-live="polite"
          className="pointer-events-none fixed inset-x-0 bottom-10 z-[100] flex justify-center px-6"
          initial={{ opacity: 0, y: 8, scale: 0.96 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: 6, scale: 0.98 }}
          transition={{ duration: 0.18, ease: "easeOut" }}
        >
          <div className="glass-panel flex items-center gap-2 rounded-full px-4 py-2 text-xs font-medium text-text shadow-[var(--shadow-pop)]">
            <span
              className={`flex h-4 w-4 shrink-0 items-center justify-center rounded-full ${ICON_STYLE[type]}`}
            >
              <Icon size={11} strokeWidth={2.5} />
            </span>
            <span className="max-w-[min(72vw,420px)] truncate">{message}</span>
          </div>
        </motion.div>
      ) : null}
    </AnimatePresence>,
    document.body,
  );
}
