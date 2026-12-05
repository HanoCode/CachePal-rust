import { useEffect, useMemo, useRef, useState } from "react";
import { Loader2 } from "lucide-react";
import { Button } from "./Button";
import { useT } from "@/lib/i18n";
import { formatBytes } from "@/lib/format";

/** 后端 scan/largefiles/duplicates 进度事件的公共形状（与 FileCleanProgress 兼容）。 */
export interface ScanProgressData {
  stage?: string;
  currentPath?: string;
  filesScanned?: number;
  bytesScanned?: number;
  foundItems?: number;
  foundBytes?: number;
  hashedFiles?: number;
  elapsedMs?: number;
  taskId?: string;
}

export type ScanKind = "disk" | "duplicate" | "largefile" | "project";

interface UnifiedScanProgressProps {
  kind: ScanKind;
  progress: ScanProgressData | null;
  /** 后端已给出真实耗时（elapsedMs）时优先使用；否则由组件本地计时兜底。 */
  startedAt?: number | null;
  onCancel?: () => void;
  onRetry?: () => void;
  /** 取消说明等附加文案；默认按 kind 给出只读提示。 */
  note?: string;
}

// 阶段文案：覆盖 duplicates（analyzing → validating → hashing）与磁盘分析（analyzing）。
const STAGE_LABEL: Record<string, string> = {
  analyzing: "扫描中",
  validating: "校验中",
  hashing: "哈希计算中",
  scanning: "扫描中",
};

const KIND_TITLE: Record<ScanKind, string> = {
  disk: "正在扫描文件夹…",
  duplicate: "正在查找重复文件…",
  largefile: "正在扫描大文件…",
  project: "正在分析项目缓存…",
};

const KIND_NOTE: Record<ScanKind, string> = {
  disk: "扫描只读取文件信息，取消不会删除或修改任何内容",
  duplicate: "只读取文件内容用于比对，取消不会删除或修改任何内容",
  largefile: "扫描只读取文件信息，取消不会删除或修改任何内容",
  project: "扫描只读取构建缓存与版本状态，取消不会删除或修改任何内容",
};

/**
 * 所有扫描页共用的进度卡片。
 *
 * 只展示后端真实字段：速度由 filesScanned / 已耗时算出，不猜测「总文件数」，
 * 因此这里不显示「预计剩余时间」——全盘扫描无法在不遍历完的情况下知道总量，
 * 编出来的数字只会误导用户。
 */
export function UnifiedScanProgress({
  kind,
  progress,
  startedAt,
  onCancel,
  onRetry,
  note,
}: UnifiedScanProgressProps) {
  const t = useT();
  const localStart = useRef<number | null>(null);
  const elapsedAnchorMs = useRef(0);
  const elapsedAnchorAt = useRef(0);
  const [tickValue, setTickValue] = useState(0);

  // 本地计时兜底：进度事件可能稀疏，没有 elapsedMs 时也要让秒数走动。
  // useEffect 依赖只跟「是否扫描」有关，避免每次 progress 更新都重建 timer。
  //
  // 间隔取 1000ms 而非 500ms：elapsedSec 经 Math.round 后精度就是秒，
  // 500ms tick 等于每秒渲染两次去刷新一个每秒才变一次的值。
  useEffect(() => {
    if (!progress) return;
    if (localStart.current == null) localStart.current = performance.now();
    const timer = setInterval(() => setTickValue((n) => n + 1), 1000);
    return () => clearInterval(timer);
  }, [Boolean(progress)]);

  // 新任务重置锚点；否则组件在多次扫描间复用时会计入上一次的耗时。
  useEffect(() => {
    elapsedAnchorMs.current = 0;
    elapsedAnchorAt.current = 0;
  }, [progress?.taskId]);

  useEffect(() => {
    const now = performance.now();
    // 首次运行时锚点为 0，若直接 now - 0 会把「页面打开时长」误当成扫描耗时。
    if (elapsedAnchorAt.current === 0) elapsedAnchorAt.current = now;
    const backendMs = progress?.elapsedMs ?? 0;
    const elapsed = backendMs > 0
      ? backendMs
      : startedAt
        ? Math.max(0, Date.now() - startedAt)
        : localStart.current == null
          ? 0
          : now - localStart.current;
    elapsedAnchorMs.current = Math.max(elapsed, elapsedAnchorMs.current + Math.max(0, now - elapsedAnchorAt.current));
    elapsedAnchorAt.current = now;
  }, [progress?.elapsedMs, startedAt]);

  const elapsedSec = useMemo(() => {
    const elapsedMs = elapsedAnchorMs.current + Math.max(0, performance.now() - elapsedAnchorAt.current);
    return Math.max(1, Math.round(elapsedMs / 1000));
    // tickValue 触发重算
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tickValue, progress?.elapsedMs]);

  if (!progress) return null;

  const scanned = progress.filesScanned ?? 0;
  const found = progress.foundItems ?? 0;
  const hashed = progress.hashedFiles ?? 0;
  const bytes = progress.bytesScanned ?? 0;
  const speed = scanned > 0 ? Math.round(scanned / elapsedSec) : 0;
  const stageText = STAGE_LABEL[progress.stage ?? ""] ?? t("扫描中");

  return (
    <div className="card p-4" aria-live="polite">
      <div className="flex items-center gap-2 text-sm">
        <Loader2 size={15} className="animate-spin text-accent" />
        <span className="font-medium">{t(KIND_TITLE[kind])}</span>
        <span className="text-xs text-text-muted">{stageText}</span>
        <span className="ml-auto text-xs text-text-muted tabular-nums">
          {t("已耗时 {time}", { time: formatDuration(t, elapsedSec) })}
        </span>
      </div>

      <div className="mt-3 h-1 overflow-hidden rounded-full bg-surface-2">
        <div className="h-full w-1/3 animate-pulse rounded-full bg-accent" />
      </div>

      <dl className="mt-3 flex flex-wrap items-center gap-x-5 gap-y-1 text-xs text-text-muted tabular-nums">
        <div className="flex items-center gap-1.5">
          <dt>{t("已扫描 {count} 项", { count: scanned.toLocaleString() })}</dt>
        </div>
        {kind === "duplicate" && progress.stage === "hashing" ? (
          <div>
            <dt>{t("已校验 {count} 项", { count: hashed.toLocaleString() })}</dt>
          </div>
        ) : (
          found > 0 && <dt>{t("已发现 {found} 项", { found: found.toLocaleString() })}</dt>
        )}
        {bytes > 0 && <dt>{formatBytes(bytes)}</dt>}
        {speed > 0 && <dt>{t("{speed} 个/秒", { speed: speed.toLocaleString() })}</dt>}
      </dl>

      {progress.currentPath && (
        <div className="mt-2 truncate font-mono text-2xs text-text-muted">{progress.currentPath}</div>
      )}

      <div className="mt-3 flex items-center justify-between gap-3">
        <p className="text-2xs text-text-muted">{note ?? t(KIND_NOTE[kind])}</p>
        <div className="flex gap-2">
          {onRetry && (
            <Button variant="secondary" size="sm" onClick={onRetry}>
              {t("重试")}
            </Button>
          )}
          {onCancel && (
            <Button variant="secondary" size="sm" onClick={onCancel}>
              {t("取消")}
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}

function formatDuration(t: (k: string, p?: Record<string, string | number>) => string, sec: number): string {
  const s = Math.max(0, Math.round(sec));
  if (s < 60) return t("{n} 秒", { n: s });
  return t("{m} 分 {s} 秒", { m: Math.floor(s / 60), s: String(s % 60).padStart(2, "0") });
}
