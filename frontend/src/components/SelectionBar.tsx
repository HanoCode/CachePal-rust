import { t } from "@/lib/i18n";
import { Button } from "@/components/Button";
import { formatBytes } from "@/lib/format";

/**
 * 选中项浮动操作栏（Purrge 式）：概览 / 缓存汇总 / 明细页共用。
 * 有勾选时出现，点击「继续清理」进入确认清单或直接清理。
 */
export function SelectionBar({
  count,
  bytes,
  onContinue,
}: {
  count: number;
  bytes: number;
  onContinue: () => void;
}) {
  if (count === 0) return null;
  return (
    <div className="fixed bottom-6 left-1/2 z-30 flex -translate-x-1/2 items-center gap-6 rounded-2xl border border-border bg-surface/90 py-3 pl-5 pr-3 shadow-pop backdrop-blur-md">
      <div>
        <div className="text-md font-medium">
          {t("已选")} <span className="tabular">{count}</span> {t("项")} · <span className="tabular">{formatBytes(bytes)}</span>
        </div>
        <div className="text-2xs text-text-muted">{t("首要清理进废纸篓，可撤销")}</div>
      </div>
      <Button variant="primary" onClick={onContinue}>
        {t("继续清理")}
      </Button>
    </div>
  );
}
