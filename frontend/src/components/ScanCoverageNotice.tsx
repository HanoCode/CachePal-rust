import { useState } from "react";
import { AlertTriangle, Copy, Plus, Settings2 } from "lucide-react";
import { Button } from "@/components/Button";
import { useT } from "@/lib/i18n";
import { copyText } from "@/lib/clipboard";
import type { ScanCoverage, ScanSkippedItem } from "@/services/types";

/**
 * Scan-side evidence (§6): one-line trigger, full evidence only on expand.
 * Data comes from the real Go scanner (SummaryDTO.coverage); no mock values.
 * FdaNotice covers the separate "needs Full Disk Access" case.
 */
const REASON_META: Record<ScanSkippedItem["reason"], { label: string; hint: string }> = {
  permissionDenied: { label: "权限不足", hint: "需要完全磁盘访问或目录读权限" },
  readErrors: { label: "读取失败", hint: "路径不存在、被占用或 I/O 错误" },
  excluded: {
    label: "安全策略排除",
    hint: "受保护文件，不计入可回收空间；可在 设置 → 安全 追加到可清理路径白名单",
  },
};

const REASON_ORDER: ScanSkippedItem["reason"][] = [
  "permissionDenied",
  "readErrors",
  "excluded",
];

function countOf(coverage: ScanCoverage, reason: ScanSkippedItem["reason"]): number {
  const counts: Record<ScanSkippedItem["reason"], number> = {
    permissionDenied: coverage.permissionDenied,
    readErrors: coverage.readErrors,
    excluded: coverage.excluded,
  };
  return counts[reason];
}

export function ScanCoverageNotice({ coverage, onOpenSettings, onAppendPaths }: {
  coverage: ScanCoverage;
  onOpenSettings?: () => void;
  onAppendPaths?: (paths: string[]) => void;
}) {
  const t = useT();
  const [open, setOpen] = useState(false);

  if (coverage.skippedCount <= 0) return null;

  const groups = REASON_ORDER.map((reason) => ({
    reason,
    count: countOf(coverage, reason),
    items: coverage.items.filter((it) => it.reason === reason),
  })).filter((g) => g.count > 0);
  const excludedPaths = groups.find((g) => g.reason === "excluded")?.items.map((it) => it.path) ?? [];

  const copyAll = () => {
    const lines = groups.flatMap((g) => [
      `[${t(REASON_META[g.reason].label)} · ${g.count}]`,
      ...g.items.map((it) => it.path),
      "",
    ]);
    void copyText(lines.join("\n"));
  };

  return (
    <div className="rounded-lg border border-destructive/30 bg-destructive-soft px-3 py-2 text-xs">
      <button
        type="button"
        onClick={() => setOpen(!open)}
        aria-expanded={open}
        className="flex w-full items-center gap-2 text-left text-text"
      >
        <AlertTriangle size={14} className="shrink-0 text-destructive" />
        <span>
          {t("本次扫描有")} {coverage.skippedCount} {t("处路径未能计入结果")}
        </span>
        <span className="ml-auto text-text-muted">{open ? "−" : "+"}</span>
      </button>
      {open && (
        <div className="mt-2 space-y-3 pl-6">
          <p className="text-text-secondary">
            {t("以下路径未计入可回收空间；其余区域照常扫描，不阻断清理。")}
          </p>
          {groups.map((g) => (
            <div key={g.reason}>
              <div className="mb-1 flex flex-wrap items-center gap-x-2 gap-y-0.5">
                <span className="font-medium text-text">{t(REASON_META[g.reason].label)}</span>
                <span className="text-text-muted">
                  · {g.count} {t("处")}
                </span>
                <span className="text-text-muted">— {t(REASON_META[g.reason].hint)}</span>
              </div>
              {g.items.length > 0 && (
                <ul className="space-y-0.5">
                  {g.items.map((it, i) => (
                    <li
                      key={`${it.path}-${i}`}
                      className="break-all font-mono text-2xs text-text-secondary"
                    >
                      {it.path}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          ))}
          {coverage.truncated && (
            <p className="text-text-muted">
              {t("路径较多，仅列出前")} {coverage.items.length} {t("条；计数为完整值。")}
            </p>
          )}
          <div className="flex flex-wrap gap-2">
            {excludedPaths.length > 0 && onAppendPaths && (
              <Button
                variant="primary"
                size="sm"
                icon={Plus}
                onClick={() => onAppendPaths(excludedPaths)}
              >
                {t("一键追加到可清理白名单")}
              </Button>
            )}
            {onOpenSettings && (
              <Button variant="secondary" size="sm" icon={Settings2} onClick={onOpenSettings}>
                {t("前往设置")}
              </Button>
            )}
            <Button variant="ghost" size="sm" icon={Copy} onClick={copyAll}>
              {t("复制全部路径")}
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
