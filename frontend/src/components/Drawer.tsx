import { t } from "@/lib/i18n";
import { useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { useScrollFade } from "@/lib/useScrollFade";
import { AnimatePresence, motion } from "motion/react";

/**
 * Right-side drawer (§6 confirm-list). Apple "fluid" behavior:
 * - 弹簧驱动（duration 0.3、bounce 0，无过冲，节奏接近 Apple sheet），因此可以
 *   在途中被抓取并反向，而不是播放固定关键帧。
 * - Enters and exits along the SAME path (from/to the right) — spatial consistency.
 * - Backdrop is subtle so the main list stays readable. Esc closes.
 * - dismissible=false keeps an active operation visible; only its owning
 *   workflow may close it. initialFocusSelector focuses the safe action.
 *
 * We animate transform/opacity only (compositor-friendly). AnimatePresence runs
 * the exit spring on unmount; `animate` starts from the live value on interrupt.
 */
export function Drawer({
  open,
  onClose,
  title,
  dismissible = true,
  initialFocusSelector,
  children,
}: {
  open: boolean;
  onClose: () => void;
  title: React.ReactNode;
  dismissible?: boolean;
  initialFocusSelector?: string;
  children: React.ReactNode;
}) {
  const scrollRef = useScrollFade<HTMLDivElement>();
  const focusRoot = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open || !dismissible) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, dismissible, onClose]);

  useEffect(() => {
    if (!open || !initialFocusSelector) return;
    focusRoot.current?.querySelector<HTMLElement>(initialFocusSelector)?.focus();
  }, [open, initialFocusSelector]);

  // 焦点陷阱：Tab 在面板内循环，关闭时归还焦点到触发元素。
  useEffect(() => {
    if (!open) return;
    const root = focusRoot.current?.closest("[role='dialog']") as HTMLElement | null;
    if (!root) return;
    const trigger = document.activeElement as HTMLElement | null;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Tab") return;
      const focusables = root.querySelectorAll<HTMLElement>(
        'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
      );
      if (focusables.length === 0) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      const active = document.activeElement as HTMLElement | null;
      if (e.shiftKey && (active === first || !root.contains(active))) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && (active === last || !root.contains(active))) {
        e.preventDefault();
        first.focus();
      }
    };
    root.addEventListener("keydown", onKeyDown);
    return () => {
      root.removeEventListener("keydown", onKeyDown);
      trigger?.focus?.();
    };
  }, [open]);

  // 与 Modal 一致：父级 .scroll-fade 的 mask-image 会限制 fixed 定位，
  // 不 Portal 到 body 时抽屉会被裁在内容区（右侧/底部被切）。
  return createPortal(
    <AnimatePresence>
      {open && (
        <div className="fixed inset-0 z-40">
          {/* Scrim: dim to focus. Fades with the panel. */}
          <motion.div
            className="absolute inset-0 bg-black/30"
            onClick={dismissible ? onClose : undefined}
            aria-hidden="true"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.18, ease: "easeOut" }}
          />
          <motion.aside
            role="dialog"
            aria-modal="true"
            aria-label={typeof title === "string" ? title : t("清单")}
            className="dialog-surface glass-panel absolute right-0 top-0 flex h-full w-[400px] flex-col"
            initial={{ x: "100%" }}
            animate={{ x: 0 }}
            exit={{ x: "100%" }}
            transition={{
              type: "spring",
              duration: 0.3,
              // 设置 duration 时 motion 以 bounce 控制过冲；bounce 0 即无回弹。
              bounce: 0,
            }}
          >
            <header className="flex h-12 shrink-0 items-center justify-between border-b border-border px-4">
              <h2 className="text-sm font-semibold">{title}</h2>
              {dismissible && (
                <button
                  type="button"
                  onClick={onClose}
                  aria-label={t("关闭")}
                  className="icon-tilt focus-ring interactive rounded-lg p-1 text-text-secondary hover:bg-surface-2 hover:text-text"
                >
                  <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
                    <path
                      d="M4 4l8 8M12 4l-8 8"
                      stroke="currentColor"
                      strokeWidth="1.5"
                      strokeLinecap="round"
                    />
                  </svg>
                </button>
              )}
            </header>
            <div ref={(node) => { focusRoot.current = node; scrollRef(node); }} className="scroll-fade flex-1 overflow-auto p-4">{children}</div>

          </motion.aside>
        </div>
      )}
    </AnimatePresence>,
    document.body,
  );
}
