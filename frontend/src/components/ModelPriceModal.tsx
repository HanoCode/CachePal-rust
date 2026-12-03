import { useEffect, useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { Modal } from "@/components/Modal";
import { Button } from "@/components/Button";
import { useT } from "@/lib/i18n";
import type { ModelPrice } from "@/services/types";
import { Hint } from "@/components/Hint";

const inputClass =
  "focus-ring h-[var(--control-h-sm)] rounded-lg border border-border bg-surface px-2 text-xs text-text shadow-sm placeholder:text-text-muted";

/**
 * 模型价格设置弹窗。
 *
 * 单价只用于本地 token 用量的估算展示，不参与清理决策，也不联网抓取。
 * 这里编辑的是设置里的 modelPrices；保存后由设置服务持久化。
 */
export function ModelPriceModal({
  open,
  onClose,
  prices,
  observedModels,
  onSave,
}: {
  open: boolean;
  onClose: () => void;
  prices: ModelPrice[];
  /** 本地用量里出现过的模型 id，用于一键补充空白行。 */
  observedModels: string[];
  onSave: (next: ModelPrice[]) => void | Promise<void>;
}) {
  const tt = useT();
  const [rows, setRows] = useState<ModelPrice[]>([]);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    setRows((prices ?? []).map((p) => ({ ...p })));
  }, [open, prices]);

  const update = (i: number, patch: Partial<ModelPrice>) => {
    setRows((prev) => prev.map((r, j) => (j === i ? { ...r, ...patch } : r)));
  };

  const addRow = (model = "") => {
    setRows((prev) => [...prev, { model, input: 0, output: 0, cacheRead: 0, cacheWrite: 0 }]);
  };

  const missingObserved = observedModels.filter(
    (m) => m && !rows.some((r) => r.model.trim().toLowerCase() === m.trim().toLowerCase())
  );

  const save = async () => {
    setSaving(true);
    try {
      await onSave(rows.filter((r) => r.model.trim() !== ""));
      onClose();
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal open={open} onClose={onClose} label={tt("模型价格设置")} width={720}>
      <div className="flex max-h-[70vh] flex-col">
        <div className="mb-1 text-base font-semibold">{tt("模型价格设置")}</div>
        <p className="mb-4 text-xs leading-relaxed text-text-muted">
          {tt("单价用于把本地 token 用量折算成估算花费，单位是美元 / 百万 token。只影响展示，不参与任何清理决策；未填单价的模型只统计 token，不计入金额。")}
        </p>

        <div className="min-h-0 flex-1 overflow-y-auto pr-1">
          <div className="grid grid-cols-[minmax(0,1.6fr)_repeat(4,minmax(0,1fr))_28px] items-center gap-2 border-b border-border pb-1.5 text-2xs text-text-muted">
            <span>{tt("模型")}</span>
            <span className="text-right">{tt("输入")}</span>
            <span className="text-right">{tt("输出")}</span>
            <span className="text-right">{tt("缓存读")}</span>
            <span className="text-right">{tt("缓存写")}</span>
            <span />
          </div>

          {rows.length === 0 && (
            <div className="py-8 text-center text-xs text-text-muted">{tt("还没有配置任何单价")}</div>
          )}

          <div className="divide-y divide-border/60">
            {rows.map((r, i) => (
              <div key={i} className="grid grid-cols-[minmax(0,1.6fr)_repeat(4,minmax(0,1fr))_28px] items-center gap-2 py-1.5">
                <input
                  aria-label={tt("模型 id")}
                  value={r.model}
                  placeholder="claude-sonnet-5-5"
                  onChange={(e) => update(i, { model: e.target.value })}
                  className={`${inputClass} w-full`}
                />
                {(["input", "output", "cacheRead", "cacheWrite"] as const).map((field) => (
                  <input
                    key={field}
                    aria-label={field}
                    type="number"
                    min={0}
                    step="0.01"
                    value={r[field]}
                    onChange={(e) => update(i, { [field]: Number(e.target.value) } as Partial<ModelPrice>)}
                    className={`${inputClass} w-full text-right tabular`}
                  />
                ))}
                <button
                  type="button"
                  aria-label={tt("删除这一行")}
                  onClick={() => setRows((prev) => prev.filter((_, j) => j !== i))}
                  className="focus-ring interactive flex h-7 w-7 items-center justify-center rounded-md text-text-muted hover:text-destructive"
                >
                  <Trash2 size={13} aria-hidden="true" />
                </button>
              </div>
            ))}
          </div>

          <div className="mt-3 flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => addRow()}
              className="focus-ring interactive inline-flex items-center gap-1 rounded-md border border-dashed border-border px-2 py-1 text-2xs text-text-secondary hover:border-accent hover:text-accent"
            >
              <Plus size={12} aria-hidden="true" />
              {tt("添加模型")}
            </button>
            {missingObserved.length > 0 && (
              <span className="text-2xs text-text-muted">{tt("本地检测到的模型：")}</span>
            )}
            {missingObserved.slice(0, 8).map((m) => (
              <Hint content={tt("添加这一模型的价格行")}><button
                key={m}
                type="button"
                onClick={() => addRow(m)}
                className="focus-ring interactive rounded-md bg-surface-2 px-2 py-1 text-2xs text-text-secondary hover:text-accent"
              >
                + {m}
              </button></Hint>
            ))}
          </div>
        </div>

        <div className="mt-4 flex items-center justify-end gap-2 border-t border-border pt-3">
          <Button variant="ghost" size="sm" onClick={onClose} disabled={saving}>
            {tt("取消")}
          </Button>
          <Button variant="primary" size="sm" onClick={() => void save()} disabled={saving}>
            {saving ? tt("保存中…") : tt("保存")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
