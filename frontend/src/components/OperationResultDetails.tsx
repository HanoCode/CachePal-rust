import { useEffect, useRef, useState } from "react";
import { Check, Copy } from "lucide-react";
import { t } from "@/lib/i18n";
import { copyText } from "@/lib/clipboard";

export interface OperationResultEntry {
  label: string;
  status: "deleted" | "skipped" | "failed";
  note?: string;
}

const GROUPS = [
  { status: "failed", label: "失败", cls: "text-destructive" },
  { status: "skipped", label: "跳过", cls: "text-text-muted" },
  { status: "deleted", label: "已删除", cls: "text-regenerable" },
] as const;

/**
 * Post-operation evidence. Terminal outcomes are grouped by status, then by
 * reason, so a repeated cause is stated once instead of once per row. Each
 * item can be copied for a bug report. Only real backend results are shown.
 */
export function OperationResultDetails({ entries }: { entries: readonly OperationResultEntry[] }) {
  const [copied, setCopied] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  async function copy(key: string, text: string) {
    if (!(await copyText(text))) return;
    window.clearTimeout(timer.current);
    setCopied(key);
    timer.current = window.setTimeout(() => setCopied(null), 1200);
  }

  return (
    <div className="space-y-3">
      {GROUPS.map(({ status, label, cls }) => {
        const items = entries.filter((entry) => entry.status === status);
        if (items.length === 0) return null;
        const reasons = new Map<string, string[]>();
        for (const item of items) {
          const reason = item.note?.trim() || t("未提供原因");
          reasons.set(reason, [...(reasons.get(reason) ?? []), item.label]);
        }
        return (
          <section key={status} className="rounded-lg border border-border bg-surface p-2.5">
            <div className="mb-1.5 flex items-center gap-2 text-2xs font-medium">
              <span className={cls}>{t(label)}</span>
              <span className="tabular text-text-muted">{items.length}</span>
            </div>
            <div className="space-y-1.5">
              {[...reasons].map(([reason, labels]) => (
                <div key={reason} className="text-2xs">
                  <div className="text-text-muted">{reason}</div>
                  {labels.map((name, index) => {
                    const key = `${status}:${index}:${name}`;
                    return (
                      <div key={key} className="flex items-center gap-2">
                        <span className="min-w-0 flex-1 truncate text-text-secondary">{name}</span>
                        <button
                          type="button"
                          aria-label={t("复制")}
                          onClick={() => void copy(key, `${name} · ${reason}`)}
                          className="focus-ring interactive shrink-0 rounded p-1 text-text-muted hover:bg-surface-2 hover:text-text"
                        >
                          {copied === key ? <Check size={12} /> : <Copy size={12} />}
                        </button>
                      </div>
                    );
                  })}
                </div>
              ))}
            </div>
          </section>
        );
      })}
    </div>
  );
}
