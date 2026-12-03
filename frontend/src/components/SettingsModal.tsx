import { t } from "@/lib/i18n";
import { useEffect } from "react";
import { AnimatePresence, motion } from "motion/react";
import { X } from "lucide-react";

/**
 * Centered settings modal (§5.2): opens over the current view with a blurred,
 * dimmed backdrop (Apple "dim to focus" + material). Esc / backdrop click
 * closes. 弹簧参数与 Drawer 保持一致（duration 0.3、bounce 0，无过冲），
 * 两种浮层共用同一种手感。
 */
export function SettingsModal({
  open,
  onClose,
  children,
}: {
  open: boolean;
  onClose: () => void;
  children: React.ReactNode;
}) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  return (
    <AnimatePresence>
      {open && (
        <div className="fixed inset-0 z-50 flex items-center justify-center p-6">
          {/* Backdrop: dim + blur the app behind (背景虚化). */}
          <motion.div
            className="absolute inset-0 bg-black/25"
            style={{ backdropFilter: "blur(14px) saturate(140%)" }}
            onClick={onClose}
            aria-hidden="true"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.18, ease: "easeOut" }}
          />

          {/* Panel: scale+fade from a slight rise — anchored to center. */}
          <motion.div
            role="dialog"
            aria-modal="true"
            aria-label={t("设置")}
            className="dialog-surface relative flex h-[560px] w-[880px] max-w-[92vw] flex-col overflow-hidden rounded-xl border border-border bg-surface"
            style={{ boxShadow: "var(--shadow-pop)" }}
            initial={{ opacity: 0, scale: 0.96, y: 12 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.97, y: 8 }}
            transition={{ type: "spring", duration: 0.3, bounce: 0 }}
          >
            <header className="flex h-12 shrink-0 items-center justify-between border-b border-border px-4">
              <h2 className="text-lg font-semibold">{t("设置")}</h2>
              <button
                type="button"
                onClick={onClose}
                aria-label={t("关闭设置")}
                className="icon-tilt focus-ring interactive rounded-lg p-1 text-text-secondary hover:bg-surface-2 hover:text-text"
              >
                <X size={16} />
              </button>
            </header>
            {/* SettingsView renders its own two-column layout inside. */}
            <div className="flex min-h-0 flex-1">{children}</div>
          </motion.div>
        </div>
      )}
    </AnimatePresence>
  );
}
