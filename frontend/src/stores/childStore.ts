import { create } from "zustand";
import type { ChildEntry } from "@/services/api";
import { CHILD_KEY_SEP } from "@/lib/selectionKeys";

interface ChildStore {
  dirLists: Record<string, ChildEntry[]>;
  kids: Record<string, ChildEntry[]>;
  setKids: (ruleId: string, list: ChildEntry[]) => void;
  setDirKids: (ruleId: string, dirPath: string, list: ChildEntry[]) => void;
  clear: () => void;
}

/** 每层列表的缓存键，与选择键共用分隔符但不冲突。 */
export function dirCacheKey(ruleId: string, dirPath: string): string {
  return ruleId + CHILD_KEY_SEP + dirPath;
}

export const useChildStore = create<ChildStore>((set) => {
  // 记录每个子项来自哪些目录，更新单层时只调整这一层的贡献。
  const owners = new Map<string, Map<string, Map<string, ChildEntry>>>();
  const order = new Map<string, number>();
  const update = (ruleId: string, dirPath: string, list: ChildEntry[]) => set((s) => {
    const cacheKey = dirCacheKey(ruleId, dirPath);
    if (s.dirLists[cacheKey] === list) return s;
    if (!order.has(cacheKey)) order.set(cacheKey, order.size);
    let byKey = owners.get(ruleId);
    if (!byKey) { byKey = new Map(); owners.set(ruleId, byKey); }
    for (const child of s.dirLists[cacheKey] ?? []) {
      const refs = byKey.get(child.key);
      refs?.delete(cacheKey);
      if (refs?.size === 0) byKey.delete(child.key);
    }
    for (const child of list) {
      let refs = byKey.get(child.key);
      if (!refs) { refs = new Map(); byKey.set(child.key, refs); }
      refs.set(cacheKey, child);
    }
    const merged: ChildEntry[] = [];
    for (const refs of byKey.values()) {
      let newest = -1;
      let chosen: ChildEntry | undefined;
      for (const [dir, child] of refs) {
        const rank = order.get(dir) ?? 0;
        if (rank > newest) { newest = rank; chosen = child; }
      }
      if (chosen) merged.push(chosen);
    }
    return {
      dirLists: { ...s.dirLists, [cacheKey]: list },
      kids: { ...s.kids, [ruleId]: merged },
    };
  });
  return {
    dirLists: {},
    kids: {},
    setKids: (ruleId, list) => update(ruleId, "", list),
    setDirKids: update,
    clear: () => { owners.clear(); order.clear(); set({ dirLists: {}, kids: {} }); },
  };
});
