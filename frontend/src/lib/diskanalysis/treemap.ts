/**
 * 磁盘空间分析 treemap 布局（移植自 temp/mangodisk 的 treemap-layout.ts 与
 * hierarchical-treemap-layout.ts，纯计算无 DOM）：squarified 矩形分区 +
 * 目录「页眉」下钻 + 余量「其他」块。输出百分比坐标，渲染与布局解耦。
 */
import type { DiskDirNode, DiskEntry } from "@/services/api";

export const TREEMAP_TILE_KINDS = { entry: "entry", remainder: "remainder" } as const;

/** 有界层级投影的最大深度（对齐 Go 端 HierarchyMaxDepth）。 */
export const CHART_MAX_DEPTH = 6;

export interface TreemapTile {
  kind: (typeof TREEMAP_TILE_KINDS)[keyof typeof TREEMAP_TILE_KINDS];
  entry: DiskEntry | null;
  bytes: number;
  entryCount: number | null;
  left: number; // 百分比
  top: number;
  width: number;
  height: number;
}

/** 「其他」余量块的点击载荷：parentPath 下分页拉取隐藏条目。 */
export interface RemainderSelection {
  parentPath: string;
  bytes: number;
  visiblePaths: string[];
}

export interface HierarchicalTreemapTile extends TreemapTile {
  key: string;
  depth: number;
  parentPath: string;
  parentBytes: number;
  branchPath: string | null;
  colorIndex: number;
  headerHeight: number;
  contentsRemainder: boolean;
  remainder?: RemainderSelection;
}

interface Rect {
  left: number;
  top: number;
  width: number;
  height: number;
}

type LayoutNode =
  | { kind: "entry"; entry: DiskEntry; bytes: number; entryCount: null }
  | { kind: "remainder"; entry: null; bytes: number; entryCount: number | null };

interface LayoutOptions {
  minimumVisibleShare?: number;
  aspectRatio?: number;
  totalBytes?: number;
  totalEntryCount?: number;
  viewport?: { width: number; height: number };
}

const DEFAULT_MINIMUM_VISIBLE_SHARE = 0.0075;
const MINIMUM_VISIBLE_PIXEL_AREA = 600;

/** 对一层条目做 squarified 布局，输出百分比矩形。 */
export function layoutSiblings(entries: DiskEntry[], options: LayoutOptions = {}): TreemapTile[] {
  const candidates = entries.filter((entry) => entry.bytes > 0).sort((left, right) => right.bytes - left.bytes);
  const listedBytes = candidates.reduce((sum, entry) => sum + entry.bytes, 0);
  const total = Math.max(listedBytes, options.totalBytes ?? 0);
  if (!(total > 0)) return [];
  const unlistedBytes = total - listedBytes;
  const viewportArea = options.viewport ? options.viewport.width * options.viewport.height : 0;
  const defaultVisibleShare =
    Number.isFinite(viewportArea) && viewportArea > 0 ? MINIMUM_VISIBLE_PIXEL_AREA / viewportArea : DEFAULT_MINIMUM_VISIBLE_SHARE;
  const minimumVisibleShare = Math.min(1, Math.max(0, options.minimumVisibleShare ?? defaultVisibleShare));
  // 按比例像素面积筛选候选；标签可见性单独处理，不影响成员资格。
  let visibleCount = candidates.length;
  while (visibleCount > 1 && candidates[visibleCount - 1].bytes / total < minimumVisibleShare) {
    visibleCount -= 1;
  }
  const requestedAspectRatio = options.aspectRatio ?? 1;
  const aspectRatio = Number.isFinite(requestedAspectRatio) && requestedAspectRatio > 0 ? requestedAspectRatio : 1;
  const remainderBytes = total - candidates.slice(0, visibleCount).reduce((sum, entry) => sum + entry.bytes, 0);
  const nodes: LayoutNode[] = candidates.slice(0, visibleCount).map((entry) => ({
    kind: TREEMAP_TILE_KINDS.entry,
    entry,
    bytes: entry.bytes,
    entryCount: null,
  }));
  if (remainderBytes > 0) {
    nodes.push({
      kind: TREEMAP_TILE_KINDS.remainder,
      entry: null,
      bytes: remainderBytes,
      // 截断的条目列表无法给出精确数目，绝不把部分计数当作权威值。
      entryCount: options.totalEntryCount !== undefined ? Math.max(0, options.totalEntryCount - visibleCount) : unlistedBytes > 0 ? null : candidates.length - visibleCount,
    });
  }
  nodes.sort((left, right) => right.bytes - left.bytes);
  return squarify(nodes, { left: 0, top: 0, width: 100 * aspectRatio, height: 100 }).map((tile) => ({
    ...tile,
    left: tile.left / aspectRatio,
    width: tile.width / aspectRatio,
  }));
}

/**
 * 多层布局：目录块画「页眉」作为可点击的下钻目标，子孙只占页眉以下的
 * 主体区域。depthLimit 限制展开层数，viewport 决定可见面积阈值。
 */
export function layoutHierarchical(
  entries: DiskEntry[],
  hierarchyRoots: DiskDirNode[],
  totalBytes: number,
  totalEntryCount: number | undefined,
  rootPath: string,
  depthLimit: number,
  viewport: { width: number; height: number }
): HierarchicalTreemapTile[] {
  const { width, height } = viewport;
  if (!(width > 0 && height > 0 && totalBytes > 0)) return [];
  const levels = Math.max(1, Math.min(CHART_MAX_DEPTH, Math.round(depthLimit)));
  const roots = new Map(hierarchyRoots.map((node) => [node.path, node]));
  const tiles: HierarchicalTreemapTile[] = [];

  function partition(
    layerEntries: DiskEntry[],
    directories: Map<string, DiskDirNode>,
    bytes: number,
    rect: Rect,
    depth: number,
    parentPath: string,
    branchPath: string | null,
    colorIndex: number,
    entryCount?: number
  ) {
    const unlisted = bytes > layerEntries.reduce((sum, entry) => sum + entry.bytes, 0);
    const siblings = layoutSiblings(layerEntries, {
      totalBytes: bytes,
      totalEntryCount: entryCount,
      viewport: { width: rect.width, height: rect.height },
      aspectRatio: rect.width / rect.height,
    });
    const visiblePaths = siblings.flatMap((tile) => (tile.entry ? [tile.entry.path] : []));
    siblings.forEach((tile, index) => {
      const path = tile.entry?.path ?? null;
      const node = path ? directories.get(path) : undefined;
      const box = {
        left: rect.left + (tile.left / 100) * rect.width,
        top: rect.top + (tile.top / 100) * rect.height,
        width: (tile.width / 100) * rect.width,
        height: (tile.height / 100) * rect.height,
      };
      if (depth === 1) {
        // 只内缩根层区域；子孙与父块共享内边。
        const insetX = Math.min(1, box.width / 2);
        const insetY = Math.min(1, box.height / 2);
        box.left += insetX;
        box.top += insetY;
        box.width -= insetX * 2;
        box.height -= insetY * 2;
      }
      const headerHeight =
        depth < levels && node && node.children.length > 0 && box.width >= 112 && box.height >= 96 ? (depth === 1 ? 24 : 18) : 0;
      const branch = depth === 1 ? path : branchPath;
      const color = depth === 1 ? index % 5 : colorIndex;
      tiles.push({
        ...tile,
        left: (box.left / width) * 100,
        top: (box.top / height) * 100,
        width: (box.width / width) * 100,
        height: (box.height / height) * 100,
        key: path ?? `${parentPath}:remainder`,
        depth,
        parentPath,
        parentBytes: bytes,
        branchPath: branch,
        colorIndex: color,
        headerHeight,
        contentsRemainder: tile.kind === TREEMAP_TILE_KINDS.remainder && (depth > 1 || unlisted),
        remainder: tile.kind === TREEMAP_TILE_KINDS.remainder ? { parentPath, bytes: tile.bytes, visiblePaths } : undefined,
      });
      if (headerHeight && node && path) {
        partition(
          node.children.map((child) => ({
            name: child.name,
            path: child.path,
            bytes: child.bytes,
            fileCount: child.fileCount,
            isDir: true,
            modifiedAt: 0,
          })),
          new Map(node.children.map((child) => [child.path, child])),
          node.bytes,
          {
            // 共享侧边与底边，避免随深度增长的沟槽。
            left: box.left,
            top: box.top + headerHeight,
            width: box.width,
            height: box.height - headerHeight,
          },
          depth + 1,
          path,
          branch,
          color,
          undefined
        );
      }
    });
  }
  partition(entries, roots, totalBytes, { left: 0, top: 0, width, height }, 1, rootPath, null, 0, totalEntryCount);
  return tiles;
}

/** squarified 分区：按最坏长宽比最小化逐行放置降序节点。 */
function squarify(nodes: LayoutNode[], rect: Rect): TreemapTile[] {
  const totalBytes = nodes.reduce((sum, node) => sum + node.bytes, 0);
  if (totalBytes <= 0 || rect.width <= 0 || rect.height <= 0) return [];
  const scale = (rect.width * rect.height) / totalBytes;
  const areas = nodes.map((node) => node.bytes * scale);
  const tiles: TreemapTile[] = [];
  let remaining = { ...rect };
  let index = 0;
  while (index < nodes.length) {
    const shortSide = Math.min(remaining.width, remaining.height);
    const rowStart = index;
    const rowAreas = [areas[index]];
    let rowArea = areas[index];
    let rowSmallest = areas[index];
    let rowLargest = areas[index];
    index += 1;
    // 加入下一项会恶化最坏长宽比时立即收行——这是 squarified 的核心判定。
    while (index < nodes.length) {
      const nextArea = areas[index];
      const nextRowArea = rowArea + nextArea;
      const nextSmallest = Math.min(rowSmallest, nextArea);
      const nextLargest = Math.max(rowLargest, nextArea);
      if (worstAspectRatio(nextRowArea, nextSmallest, nextLargest, shortSide) <= worstAspectRatio(rowArea, rowSmallest, rowLargest, shortSide)) {
        rowAreas.push(nextArea);
        rowArea = nextRowArea;
        rowSmallest = nextSmallest;
        rowLargest = nextLargest;
        index += 1;
      } else {
        break;
      }
    }
    const thickness = shortSide > 0 ? rowArea / shortSide : 0;
    if (remaining.width >= remaining.height) {
      let top = remaining.top;
      rowAreas.forEach((area, rowIndex) => {
        const h = thickness > 0 ? area / thickness : 0;
        tiles.push({ ...nodes[rowStart + rowIndex], left: remaining.left, top, width: thickness, height: h });
        top += h;
      });
      remaining = { left: remaining.left + thickness, top: remaining.top, width: Math.max(0, remaining.width - thickness), height: remaining.height };
    } else {
      let left = remaining.left;
      rowAreas.forEach((area, rowIndex) => {
        const w = thickness > 0 ? area / thickness : 0;
        tiles.push({ ...nodes[rowStart + rowIndex], left, top: remaining.top, width: w, height: thickness });
        left += w;
      });
      remaining = { left: remaining.left, top: remaining.top + thickness, width: remaining.width, height: Math.max(0, remaining.height - thickness) };
    }
  }
  return tiles;
}

function worstAspectRatio(rowArea: number, smallestArea: number, largestArea: number, side: number): number {
  if (rowArea <= 0 || smallestArea <= 0 || side <= 0) return Number.POSITIVE_INFINITY;
  const rowAreaSquared = rowArea * rowArea;
  const sideSquared = side * side;
  return Math.max((sideSquared * largestArea) / rowAreaSquared, rowAreaSquared / (sideSquared * smallestArea));
}
