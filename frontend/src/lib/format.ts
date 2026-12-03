import { t } from "@/lib/i18n";
import type { CacheSource, DiskInfo } from "@/services/types";
/** Display helpers. Bytes arrive pre-computed from the backend (§1). */

/** 磁盘四段口径：可直接清理 / 需你决定 / 其他已用 / 可用。顶栏无明细时用 reclaimableBytes 兜底。 */
export interface DiskBreakdown {
  safeBytes: number;
  reviewBytes: number;
  otherBytes: number;
  freeBytes: number;
  usedBytes: number;
  totalBytes: number;
}

export function diskBreakdown(disk: DiskInfo, sources?: CacheSource[]): DiskBreakdown {
  const totalBytes = Math.max(1, disk.totalBytes);
  const freeBytes = Math.max(0, Math.min(disk.freeBytes, disk.totalBytes));
  const usedBytes = Math.max(0, disk.totalBytes - freeBytes);

  let safe = 0;
  let review = 0;
  if (sources) {
    for (const s of sources) {
      for (const it of s.items) {
        if (it.selectable === false) continue;
        if (it.regenerability === "regenerable") safe += it.bytes;
        else review += it.bytes;
      }
    }
  } else {
    safe = disk.reclaimableBytes;
  }
  // 漏斗约束：各段不得超过已用量，避免比例条溢出 100%。
  const safeBytes = Math.max(0, Math.min(safe, usedBytes));
  const reviewBytes = Math.max(0, Math.min(review, usedBytes - safeBytes));
  const otherBytes = Math.max(0, usedBytes - safeBytes - reviewBytes);

  return { safeBytes, reviewBytes, otherBytes, freeBytes, usedBytes, totalBytes };
}

const UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

/** Human-readable size: 1234567 → "1.2 MB". Lists show this, not raw bytes. */
export function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 B";
  const exp = Math.min(
    Math.floor(Math.log(bytes) / Math.log(1024)),
    UNITS.length - 1,
  );
  const value = bytes / 1024 ** exp;
  const decimals = exp === 0 || value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(decimals)} ${UNITS[exp]}`;
}

/** Full precision for the hover tooltip (§1). */
/** 带符号的空间变化：用于预测 vs 实际对账，正值表示可用空间净增加。 */
export function formatSignedBytes(bytes: number): string {
  if (bytes > 0) return `+${formatBytes(bytes)}`;
  if (bytes < 0) return `-${formatBytes(-bytes)}`;
  return formatBytes(0);
}

export function formatBytesExact(bytes: number): string {
  return `${bytes.toLocaleString("en-US")} ${t("字节")}`;
}

/** "12 天前" / t("今天") from a day count. */
export function formatDaysAgo(days: number | null): string {
  if (days === null) return "—";
  if (days === 0) return t("今天");
  if (days === 1) return t("{n} 天前", { n: 1 });
  return t("{n} 天前", { n: days });
}

/** Relative scan time: ISO → t("刚刚") / "N 分钟前". */
export function formatScanTime(iso: string): string {
  const diffMin = Math.floor((Date.now() - new Date(iso).getTime()) / 60000);
  if (diffMin < 1) return t("刚刚");
  if (diffMin < 60) return t("{n} 分钟前", { n: diffMin });
  const h = Math.floor(diffMin / 60);
  if (h < 24) return t("{n} 小时前", { n: h });
  return t("{n} 天前", { n: Math.floor(h / 24) });
}

/** Thousands-separated count. */
export function formatCount(n: number): string {
  return n.toLocaleString("en-US");
}

/** Format seconds into "just now" / "N seconds ago". */
export function formatSecondsAgo(seconds: number): string {
  if (seconds < 1) return t("刚刚");
  if (seconds < 60) return t("{n} 秒前", { n: seconds });
  const min = Math.floor(seconds / 60);
  if (min < 60) return t("{n} 分钟前", { n: min });
  const h = Math.floor(min / 60);
  return t("{n} 小时前", { n: h });
}
