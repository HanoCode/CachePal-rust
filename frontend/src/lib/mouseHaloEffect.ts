import { useEffect, useRef } from "react";

// Halo effect configuration
const HALO_CONFIG = {
  // Size of the halo in pixels
  size: 80,
  // Glow intensity
  opacity: 0.3,
  // Smoothness of movement
  ease: 0.15,
  // Color (uses the accent color from tokens)
  color: "var(--accent)",
};

/**
 * Mouse halo / cursor glow effect.
 *
 * The hook only attaches listeners, creates the DOM node, and starts the
 * animation frame loop when `enabled` is true. When disabled, all of those
 * resources are released so the setting is genuinely off (no lingering glow,
 * no background work).
 */
export function useMouseHalo(enabled: boolean) {
  // Track mouse position via ref (no re-renders on mousemove)
  const mouse = useRef({ x: -HALO_CONFIG.size, y: -HALO_CONFIG.size });
  const halo = useRef<HTMLDivElement | null>(null);
  const raf = useRef<number | null>(null);

  useEffect(() => {
    if (!enabled) {
      // Fully tear down when disabled so the glow cannot be visible.
      if (raf.current) {
        cancelAnimationFrame(raf.current);
        raf.current = null;
      }
      if (halo.current) {
        halo.current.remove();
        halo.current = null;
      }
      return;
    }

    // Create halo element
    const element = document.createElement("div");
    element.style.position = "fixed";
    element.style.pointerEvents = "none";
    element.style.zIndex = "9999";
    element.style.width = `${HALO_CONFIG.size}px`;
    element.style.height = `${HALO_CONFIG.size}px`;
    element.style.borderRadius = "50%";
    element.style.background = `radial-gradient(circle, ${HALO_CONFIG.color} 0%, transparent 70%)`;
    element.style.opacity = String(HALO_CONFIG.opacity);
    element.style.transform = "translate(-50%, -50%)";
    element.style.transition = "opacity 0.2s ease-out";
    element.style.left = `${mouse.current.x}px`;
    element.style.top = `${mouse.current.y}px`;
    document.body.appendChild(element);
    halo.current = element;

    const handleMouseMove = (e: MouseEvent) => {
      mouse.current = { x: e.clientX, y: e.clientY };
      if (raf.current === null && !document.hidden) raf.current = requestAnimationFrame(update);
    };
    window.addEventListener("mousemove", handleMouseMove);

    let lastX = mouse.current.x;
    let lastY = mouse.current.y;

    const update = () => {
      if (!halo.current) return;
      const targetX = mouse.current.x;
      const targetY = mouse.current.y;
      const x = lastX + (targetX - lastX) * HALO_CONFIG.ease;
      const y = lastY + (targetY - lastY) * HALO_CONFIG.ease;
      lastX = x;
      lastY = y;
      halo.current.style.left = `${x}px`;
      halo.current.style.top = `${y}px`;
      // 追上指针后暂停；下次移动重新唤醒，不在静止状态常驻 rAF。
      if (!document.hidden && (Math.abs(targetX - x) > 0.1 || Math.abs(targetY - y) > 0.1)) {
        raf.current = requestAnimationFrame(update);
      } else {
        raf.current = null;
      }
    };

    return () => {
      window.removeEventListener("mousemove", handleMouseMove);
      if (raf.current) {
        cancelAnimationFrame(raf.current);
        raf.current = null;
      }
      element.remove();
      halo.current = null;
    };
  }, [enabled]);
}