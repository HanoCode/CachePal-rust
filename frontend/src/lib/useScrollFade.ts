import { useCallback, useEffect, useRef } from "react";

/**
 * Marks a scroll container with data-fade-top / data-fade-bottom while more
 * content remains beyond that edge. Pair with the `.scroll-fade` CSS utility.
 * Uses a callback ref so conditionally mounted lists are handled too.
 */
export function useScrollFade<T extends HTMLElement>() {
  const cleanup = useRef<(() => void) | null>(null);

  const ref = useCallback((node: T | null) => {
    cleanup.current?.();
    cleanup.current = null;
    if (!node) return;

    const update = () => {
      node.dataset.fadeTop = node.scrollTop > 2 ? "true" : "false";
      node.dataset.fadeBottom =
        node.scrollHeight - node.scrollTop - node.clientHeight > 2 ? "true" : "false";
    };

    const ro = new ResizeObserver(update);
    const observed = new Set<Element>();
    const syncChildren = () => {
      const children = new Set(Array.from(node.children));
      for (const child of observed) {
        if (!children.has(child)) {
          ro.unobserve(child);
          observed.delete(child);
        }
      }
      for (const child of children) {
        if (!observed.has(child)) {
          ro.observe(child);
          observed.add(child);
        }
      }
    };

    const mo = new MutationObserver(() => {
      syncChildren();
      update();
    });

    node.addEventListener("scroll", update, { passive: true });
    ro.observe(node);
    syncChildren();
    mo.observe(node, { childList: true, subtree: true, characterData: true });
    update();

    cleanup.current = () => {
      node.removeEventListener("scroll", update);
      ro.disconnect();
      mo.disconnect();
      observed.clear();
    };
  }, []);

  useEffect(() => () => cleanup.current?.(), []);

  return ref;
}
