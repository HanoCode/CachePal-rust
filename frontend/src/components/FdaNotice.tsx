import { useEffect, useState } from "react";
import { ShieldAlert } from "lucide-react";
import { Button } from "@/components/Button";
import { fetchFdaStatus, openPrivacySettings, type FdaStatus } from "@/services/api";
import { useT } from "@/lib/i18n";

/**
 * FDA 分级降级提示：仅当 macOS 完全磁盘访问被拒、且存在不可用分类时显示。
 * 折叠的是受保护分类，其他类别照常工作；不阻断扫描。
 */
export function FdaNotice() {
  const t = useT();
  const [status, setStatus] = useState<FdaStatus | null>(null);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    let alive = true;
    void fetchFdaStatus()
      .then((s) => {
        if (alive) setStatus(s);
      })
      .catch(() => {
        /* FDA 探测失败不改变 UI */
      });
    return () => {
      alive = false;
    };
  }, []);

  if (!status || !status.isMacOS || status.granted) return null;
  const blocked = status.categories.filter((c) => c.needsFDA && !c.available);
  if (blocked.length === 0) return null;

  return (
    <div className="mb-3 rounded-lg border border-destructive/30 bg-destructive-soft px-3 py-2 text-xs">
      <button
        type="button"
        onClick={() => setOpen(!open)}
        className="flex w-full items-center gap-2 text-left text-text"
        aria-expanded={open}
      >
        <ShieldAlert size={14} className="shrink-0 text-destructive" />
        <span>{t("部分区域需要完全磁盘访问才能扫描")}</span>
        <span className="ml-auto text-text-muted">{open ? "−" : "+"}</span>
      </button>
      {open && (
        <div className="mt-2 space-y-2 pl-6">
          <p className="text-text-secondary">
            {t("未授权的分类已折叠，其他分类可以正常扫描和清理。")}
          </p>
          <ul className="list-disc pl-4 text-text-muted">
            {blocked.map((c) => (
              <li key={c.id}>{t(c.reason || "需要完全磁盘访问才能扫描此区域")}</li>
            ))}
          </ul>
          <Button variant="secondary" onClick={() => void openPrivacySettings()}>
            {t("前往系统设置")}
          </Button>
        </div>
      )}
    </div>
  );
}
