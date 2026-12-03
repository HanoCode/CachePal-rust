import { useCallback, useEffect, useRef, useState } from "react";
import { History } from "lucide-react";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { useT } from "@/lib/i18n";
import { listSkillHistory, restoreSkillVersion } from "@/services/api";
import type { SkillVersion } from "@/services/types";

/**
 * 版本历史弹窗（对齐 cleanzo SkillHistory）：列出升级/替换/恢复前保存的
 * 快照，可恢复到原始路径；目标路径已被占用时先快照当前内容再替换。
 */

/** 后端错误码 → 文案。 */
function historyError(t: (k: string) => string, error: string): string {
  const map: Record<string, string> = {
    "restore-occupied": t("目标路径已被占用，需要确认后替换。"),
    mismatch: t("快照校验失败，可能已损坏。"),
    "not-a-skill": t("恢复目标不在技能目录内，已拒绝。"),
    "git-skill-use-git": t("Git 工作区请用 git 自身的回退能力。"),
  };
  return map[error] ?? error;
}

const ACTION_LABEL: Record<string, string> = {
  upgrade: "升级前",
  rollback: "恢复前",
  restore: "移除/替换前",
};

export function SkillHistoryButton({
  disabled,
  onChanged,
}: {
  disabled?: boolean;
  onChanged: () => void | Promise<void>;
}) {
  const tt = useT();
  const t = tt as unknown as (key: string, params?: Record<string, unknown>) => string;
  const [open, setOpen] = useState(false);
  const [entries, setEntries] = useState<SkillVersion[] | null>(null);
  const [selected, setSelected] = useState<SkillVersion | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const request = useRef(0);

  const load = useCallback(async () => {
    const token = ++request.current;
    setEntries(null);
    setError("");
    try {
      const versions = await listSkillHistory();
      if (token === request.current) setEntries(versions);
    } catch (e) {
      if (token === request.current) setError(historyError(t, String((e as Error)?.message ?? e)));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!open) return;
    void load();
    return () => {
      request.current++;
    };
  }, [load, open]);

  async function restore(version: SkillVersion) {
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await restoreSkillVersion(version.id, version.exists);
      setSelected(null);
      setNotice(tt("已恢复"));
      await load();
      await onChanged();
    } catch (e) {
      setError(historyError(t, String((e as Error)?.message ?? e)));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <Button variant="secondary" size="sm" icon={History} disabled={disabled} onClick={() => setOpen(true)}>
        {tt("版本历史")}
      </Button>
      <Modal open={open} onClose={() => !busy && setOpen(false)} label={tt("版本历史")} width={560}>
        <h2 className="text-lg font-semibold">{selected ? tt("确认恢复") : tt("版本历史")}</h2>
        <p className="mt-1 text-xs text-text-muted">
          {selected
            ? selected.exists
              ? tt("恢复到原始路径，当前文件夹会先保存到版本历史。")
              : tt("恢复到原始路径。")
            : tt("这些是技能升级/替换前自动保存的快照，可随时恢复。")}
        </p>
        {error && <p role="alert" className="mt-2 break-words text-sm text-destructive">{error}</p>}
        {notice && <p role="status" className="mt-2 text-sm">{notice}</p>}
        {selected ? (
          <div className="mt-3 space-y-3">
            <p className="break-all rounded-lg bg-surface-2 p-3 font-mono text-xs">{selected.path}</p>
            <div className="flex justify-end gap-2">
              <Button variant="secondary" disabled={busy} onClick={() => setSelected(null)}>
                {tt("取消")}
              </Button>
              <Button variant="primary" disabled={busy} onClick={() => void restore(selected)}>
                {busy ? tt("正在恢复…") : selected.exists ? tt("恢复并替换") : tt("恢复")}
              </Button>
            </div>
          </div>
        ) : (
          <div className="mt-3">
            {!entries && !error && <p className="py-4 text-sm text-text-muted">{tt("正在读取…")}</p>}
            {entries?.length === 0 && (
              <p className="py-4 text-sm text-text-muted">{tt("暂无可恢复的版本。")}</p>
            )}
            {!!entries?.length && (
              <ul className="max-h-72 space-y-2 overflow-y-auto pr-1">
                {entries.map((entry) => (
                  <li key={entry.id} className="flex items-center gap-2 rounded-lg border border-border px-3 py-2">
                    <div className="min-w-0 flex-1">
                      <div className="text-sm">
                        <strong className="break-all">{entry.name}</strong>
                        <span className="ml-2 rounded-sm bg-surface-2 px-1.5 py-0.5 text-2xs text-text-secondary">
                          {tt(ACTION_LABEL[entry.action] ?? entry.action)}
                        </span>
                        {!entry.exists && (
                          <span className="ml-1.5 rounded-sm bg-destructive-soft px-1.5 py-0.5 text-2xs text-destructive">
                            {tt("目录已不存在")}
                          </span>
                        )}
                      </div>
                      <p className="mt-0.5 break-all font-mono text-2xs text-text-muted">{entry.path}</p>
                      <time className="text-2xs text-text-muted">{new Date(entry.at).toLocaleString()}</time>
                    </div>
                    <Button
                      variant="ghost"
                      size="sm"
                      disabled={busy}
                      onClick={() => {
                        setError("");
                        setSelected(entry);
                      }}
                    >
                      {tt("恢复")}
                    </Button>
                  </li>
                ))}
              </ul>
            )}
            <div className="mt-4 flex justify-end">
              <Button variant="secondary" size="sm" disabled={busy} onClick={() => setOpen(false)}>
                {tt("关闭")}
              </Button>
            </div>
          </div>
        )}
      </Modal>
    </>
  );
}
