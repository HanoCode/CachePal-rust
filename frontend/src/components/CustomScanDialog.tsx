/**
 * MangoDisk-style custom cleanup dialog: multiple named rules, each with
 * directories, filename globs, size range, modified-age, recursion and empty
 * directory cleanup. Shared by all pages with a "自定义清理" scan mode.
 */
import { useEffect, useMemo, useState } from "react";
import { Copy, FolderOpen, FolderPlus, Plus, Trash2, X } from "lucide-react";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { Select, TextField } from "@/components/controls";
import { showToast } from "@/stores/toastStore";
import type {
  CustomCleanupPreferencesDTO,
  CustomCleanupRuleDTO,
  CustomScanPrepareDTO,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services/models.js";
import * as CustomCleanupService from "../../bindings/github.com/HanoCode/CachePal/internal/services/customcleanupservice.js";
import {
  MAX_CUSTOM_RULES,
  MAX_FILTER_DAYS,
  MAX_ROOTS_PER_RULE,
  MAX_TEXT_LENGTH,
  cloneCustomRule,
  createCustomRule,
  emptyPreferences,
  mbFromText,
  mbText,
  mergeRoots,
  patternsFromText,
  preferencesFingerprint,
  validateCustomRule,
  type ModifiedMode,
} from "@/lib/customCleanup";
import { Hint } from "@/components/Hint";

export interface CustomScanPayload {
  prefs: CustomCleanupPreferencesDTO;
  prepare: CustomScanPrepareDTO;
}

type TFunc = (key: string, params?: Record<string, string | number>) => string;

export function CustomScanDialog({
  open,
  onClose,
  onScan,
  t,
}: {
  open: boolean;
  onClose: () => void;
  onScan: (payload: CustomScanPayload) => void;
  t: TFunc;
}) {
  const [drafts, setDrafts] = useState<CustomCleanupRuleDTO[]>([]);
  const [activeId, setActiveId] = useState("");
  const [includeStandard, setIncludeStandard] = useState(true);
  const [savedFingerprint, setSavedFingerprint] = useState("");
  const [validationRequested, setValidationRequested] = useState(false);
  const [saving, setSaving] = useState(false);
  const [dropActive, setDropActive] = useState(false);
  const [examplesOpen, setExamplesOpen] = useState(false);

  const active = drafts.find((r) => r.id === activeId) ?? null;
  const dirty = useMemo(
    () => preferencesFingerprint({ schemaVersion: 1, includeStandardRules: includeStandard, rules: drafts }) !== savedFingerprint,
    [drafts, includeStandard, savedFingerprint],
  );

  useEffect(() => {
    if (!open) return;
    let alive = true;
    void CustomCleanupService.LoadPreferences()
      .then((prefs) => {
        if (!alive) return;
        const loaded = prefs?.rules?.length ? prefs.rules.map(cloneCustomRule) : [createCustomRule()];
        setDrafts(loaded);
        setActiveId(loaded[0].id);
        setIncludeStandard(prefs?.includeStandardRules ?? true);
        setSavedFingerprint(
          preferencesFingerprint({
            schemaVersion: 1,
            includeStandardRules: prefs?.includeStandardRules ?? true,
            rules: prefs?.rules?.map(cloneCustomRule) ?? [],
          }),
        );
        setValidationRequested(false);
        setExamplesOpen(false);
      })
      .catch(() => {
        if (!alive) return;
        const rule = createCustomRule();
        setDrafts([rule]);
        setActiveId(rule.id);
        setSavedFingerprint("");
      });
    return () => {
      alive = false;
    };
  }, [open]);

  const patch = (next: Partial<CustomCleanupRuleDTO>) => {
    if (!active) return;
    setDrafts((prev) => prev.map((r) => (r.id === active.id ? { ...r, ...next } : r)));
  };

  const addRule = () => {
    if (drafts.length >= MAX_CUSTOM_RULES) return;
    const rule = createCustomRule();
    setDrafts((prev) => [...prev, rule]);
    setActiveId(rule.id);
    setValidationRequested(false);
  };

  const copyRule = (rule: CustomCleanupRuleDTO, index: number) => {
    if (drafts.length >= MAX_CUSTOM_RULES) return;
    const copy = cloneCustomRule(rule);
    copy.id = createCustomRule().id;
    copy.name = `${rule.name.trim() || t("未命名规则 {n}", { n: index + 1 })} 副本`.slice(0, MAX_TEXT_LENGTH);
    setDrafts((prev) => {
      const at = prev.findIndex((r) => r.id === rule.id);
      const next = [...prev];
      next.splice(at + 1, 0, copy);
      return next;
    });
    setActiveId(copy.id);
  };

  const removeRule = (id: string) => {
    setDrafts((prev) => {
      const at = prev.findIndex((r) => r.id === id);
      const next = prev.filter((r) => r.id !== id);
      if (activeId === id) setActiveId(next[Math.min(at, next.length - 1)]?.id ?? "");
      return next;
    });
  };

  const addDirectories = (paths: string[]) => {
    if (!active || paths.length === 0) return;
    const merged = mergeRoots(active.roots ?? [], paths);
    patch({ roots: merged });
    if (merged.length < (active.roots ?? []).length + paths.length) {
      showToast(t("已折叠重叠目录或达到每规则 {n} 个目录上限", { n: MAX_ROOTS_PER_RULE }), "info");
    }
  };

  const chooseDirectories = async () => {
    try {
      const paths = await CustomCleanupService.SelectFolders();
      await addDirectories(paths ?? []);
    } catch (e) {
      showToast(String(e), "error");
    }
  };

  const persist = async (scan: boolean) => {
    const invalid = drafts.find((r) => {
      const v = validateCustomRule(r);
      return v.missingName || v.missingDirectories || v.missingPatterns || v.patternsInvalid || v.sizeRangeInvalid || v.modifiedTimeInvalid;
    });
    if (invalid) {
      setValidationRequested(true);
      setActiveId(invalid.id);
      return;
    }
    const prefs: CustomCleanupPreferencesDTO = {
      schemaVersion: 1,
      includeStandardRules: includeStandard,
      rules: drafts.map(cloneCustomRule),
    };
    setSaving(true);
    try {
      await CustomCleanupService.SavePreferences(prefs);
      setSavedFingerprint(preferencesFingerprint(prefs));
      if (scan) {
        const prepare = await CustomCleanupService.PrepareScan(prefs);
        onScan({ prefs, prepare });
        onClose();
      } else {
        showToast(t("规则已保存"), "success");
      }
    } catch (e) {
      showToast(String(e), "error");
    } finally {
      setSaving(false);
    }
  };

  const v = active ? validateCustomRule(active) : null;
  const errorText = (key: keyof ReturnType<typeof validateCustomRule>) =>
    validationRequested && v?.[key] ? t(`custom.${String(key)}`) : "";

  return (
    <Modal open={open} onClose={onClose} label={t("自定义清理")} width={880}>
      <div className="flex min-h-[520px] flex-col">
        <h2 className="text-lg font-semibold text-text">{t("自定义清理")}</h2>
        <p className="mt-1 text-xs text-text-secondary">{t("设置扫描目录和文件条件")}</p>

        <div className="mt-4 grid min-h-0 flex-1 grid-cols-[170px_minmax(0,1fr)] overflow-hidden rounded-lg border border-border">
          <aside className="flex min-h-0 flex-col border-r border-border bg-surface-2">
            <div className="max-h-[380px] min-h-0 flex-1 space-y-1 overflow-y-auto p-2">
              {drafts.map((rule, index) => (
                <div
                  key={rule.id}
                  className={`group flex items-center rounded-lg ${activeId === rule.id ? "bg-accent-soft" : "hover:bg-surface"}`}
                >
                  <button
                    type="button"
                    onClick={() => setActiveId(rule.id)}
                    className="min-w-0 flex-1 px-2.5 py-2 text-left"
                  >
                    <span className={`block truncate text-xs font-semibold ${validationRequested && validateCustomRule(rule).missingName ? "text-danger" : "text-text"}`}>
                      {rule.name.trim() || t("未命名规则 {n}", { n: index + 1 })}
                    </span>
                    <span className="mt-0.5 block text-2xs text-text-secondary">
                      {t("{n} 个目录", { n: rule.roots?.length ?? 0 })}
                    </span>
                  </button>
                  <div className="hidden shrink-0 gap-0.5 pr-1 group-hover:flex group-focus-within:flex">
                    <Hint content={t("复制规则")}><button type="button" aria-label={t("复制规则")} onClick={() => copyRule(rule, index)} className="rounded p-1 text-text-muted hover:bg-surface hover:text-text">
                      <Copy size={12} />
                    </button></Hint>
                    <Hint content={t("删除规则")}><button type="button" aria-label={t("删除规则")} onClick={() => removeRule(rule.id)} className="rounded p-1 text-text-muted hover:bg-surface hover:text-danger">
                      <Trash2 size={12} />
                    </button></Hint>
                  </div>
                </div>
              ))}
            </div>
            <div className="border-t border-border p-2">
              <Button size="sm" onClick={addRule} disabled={drafts.length >= MAX_CUSTOM_RULES} className="w-full justify-start">
                <Plus size={13} /> {t("添加规则")}
              </Button>
            </div>
          </aside>

          {active ? (
            <div className="max-h-[480px] min-h-0 space-y-3 overflow-y-auto p-4">
              <div>
                <div className="mb-1 flex items-baseline gap-2">
                  <label className="text-xs font-medium text-text">{t("规则名称")}</label>
                  {errorText("missingName") && <span className="text-2xs text-danger">{errorText("missingName")}</span>}
                </div>
                <TextField
                  label={t("规则名称")}
                  value={active.name}
                  onChange={(name) => patch({ name })}
                  placeholder={t("例如：旧日志文件")}
                  className="w-full"
                />
              </div>

              <div>
                <div className="mb-1 flex items-baseline justify-between gap-2">
                  <div className="flex items-baseline gap-2">
                    <span className="text-xs font-medium text-text">{t("扫描目录")}</span>
                    <span className="text-2xs text-text-secondary">{t("{n} 个目录", { n: active.roots?.length ?? 0 })}</span>
                    {errorText("missingDirectories") && <span className="text-2xs text-danger">{errorText("missingDirectories")}</span>}
                  </div>
                  <Button size="sm" onClick={() => void chooseDirectories()} icon={FolderPlus}>{t("选择目录")}</Button>
                </div>
                <div
                  onDragOver={(e) => { e.preventDefault(); setDropActive(true); }}
                  onDragLeave={() => setDropActive(false)}
                  onDrop={(e) => {
                    e.preventDefault();
                    setDropActive(false);
                    const paths = Array.from(e.dataTransfer.files)
                      .map((f) => (f as File & { path?: string }).path)
                      .filter((p): p is string => Boolean(p));
                    void addDirectories(paths);
                  }}
                  className={`flex min-h-[112px] flex-col overflow-hidden rounded-lg border border-dashed ${
                    dropActive || errorText("missingDirectories") ? "border-accent bg-accent-soft" : "border-border"
                  }`}
                >
                  {(active.roots ?? []).length > 0 ? (
                    <div className="max-h-[104px] flex-1 overflow-y-auto">
                      {(active.roots ?? []).map((root) => (
                        <div key={root} className="group flex items-center gap-2 border-b border-border px-2.5 py-1.5 last:border-0">
                          <Hint content={root}><span className="min-w-0 flex-1 truncate font-mono text-2xs text-text">{root}</span></Hint>
                          <Hint content={t("在访达中显示")}><button type="button" aria-label={t("在访达中显示")} onClick={() => void CustomCleanupService.Reveal(root)} className="rounded p-1 text-text-muted hover:bg-surface hover:text-text">
                            <FolderOpen size={13} />
                          </button></Hint>
                          <Hint content={t("移除目录")}><button type="button" aria-label={t("移除目录")} onClick={() => patch({ roots: (active.roots ?? []).filter((p) => p !== root) })} className="rounded p-1 text-text-muted hover:bg-surface hover:text-danger">
                            <X size={13} />
                          </button></Hint>
                        </div>
                      ))}
                    </div>
                  ) : (
                    <button type="button" onClick={() => void chooseDirectories()} className="flex flex-1 flex-col items-center justify-center gap-1 py-3 text-text-muted hover:text-text">
                      <FolderPlus size={18} />
                      <span className="text-xs">{t("选择目录")}</span>
                      <span className="text-2xs">{t("或将文件夹拖入此处")}</span>
                    </button>
                  )}
                </div>
              </div>

              <div>
                <div className="mb-1 flex items-baseline gap-2">
                  <label className="text-xs font-medium text-text">{t("文件名")}</label>
                  {errorText("missingPatterns") && <span className="text-2xs text-danger">{errorText("missingPatterns")}</span>}
                  {errorText("patternsInvalid") && <span className="text-2xs text-danger">{errorText("patternsInvalid")}</span>}
                  <button type="button" onClick={() => setExamplesOpen((v) => !v)} className="ml-auto text-2xs text-text-muted hover:text-text">ⓘ {t("查看示例")}</button>
                </div>
                <TextField
                  label={t("文件名")}
                  value={(active.namePatterns ?? []).join(", ")}
                  onChange={(value) => patch({ namePatterns: patternsFromText(value) })}
                  placeholder="*.tmp"
                  className="w-full"
                />
                {examplesOpen && (
                  <div className="mt-1 space-y-1 rounded-lg border border-border bg-surface-2 p-2 text-2xs text-text-secondary">
                    <div><code className="font-semibold text-text">*.log</code> — {t("匹配扩展名")}</div>
                    <div><code className="font-semibold text-text">cache-?.tmp</code> — {t("匹配单个字符")}</div>
                    <div><code className="font-semibold text-text">*.log, *.tmp</code> — {t("多个条件用逗号分隔")}</div>
                  </div>
                )}
                <p className="mt-1 text-2xs text-text-muted">{t("使用 * 或 ? 匹配文件名，多个条件用逗号分隔")}</p>
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="mb-1 block text-xs font-medium text-text">{t("最小大小（MB）")}</label>
                  <input type="number" min="0" aria-label={t("最小大小（MB）")} value={mbText(active.minimumMB)} placeholder={t("不限")} onChange={(e) => patch({ minimumMB: mbFromText(e.target.value) })} className="focus-ring h-[var(--control-h)] w-full rounded-lg border border-border bg-surface px-2.5 text-xs text-text placeholder:text-text-muted" />
                </div>
                <div>
                  <div className="mb-1 flex items-baseline gap-2">
                    <label className="text-xs font-medium text-text">{t("最大大小（MB）")}</label>
                    {errorText("sizeRangeInvalid") && <span className="text-2xs text-danger">{errorText("sizeRangeInvalid")}</span>}
                  </div>
                  <input type="number" min="0" aria-label={t("最大大小（MB）")} value={mbText(active.maximumMB)} placeholder={t("不限")} onChange={(e) => patch({ maximumMB: mbFromText(e.target.value) })} className="focus-ring h-[var(--control-h)] w-full rounded-lg border border-border bg-surface px-2.5 text-xs text-text placeholder:text-text-muted" />
                </div>
              </div>

              <div>
                <div className="mb-1 flex items-baseline gap-3">
                  <span className="text-xs font-medium text-text">{t("文件修改时间")}</span>
                  {errorText("modifiedTimeInvalid") && <span className="text-2xs text-danger">{errorText("modifiedTimeInvalid")}</span>}
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <Select<ModifiedMode>
                    value={active.modifiedMode as ModifiedMode}
                    onChange={(modifiedMode) => patch({ modifiedMode, modifiedDays: modifiedMode === "any" ? active.modifiedDays : active.modifiedDays || 30 })}
                    label={t("文件修改时间")}
                    options={[
                      { value: "any", label: t("不限") },
                      { value: "olderThan", label: t("早于 N 天") },
                      { value: "newerThan", label: t("晚于 N 天") },
                    ]}
                  />
                  <input
                    type="number"
                    min="1"
                    max={MAX_FILTER_DAYS}
                    disabled={active.modifiedMode === "any"}
                    aria-label={t("天数")}
                    value={active.modifiedDays}
                    onChange={(e) => patch({ modifiedDays: Number(e.target.value) || 0 })}
                    className="focus-ring h-[var(--control-h)] w-full rounded-lg border border-border bg-surface px-2.5 text-xs text-text disabled:opacity-40"
                  />
                </div>
              </div>

              <div className="flex flex-wrap gap-x-6 gap-y-2 pt-1">
                <label className="flex items-center gap-2 text-xs text-text">
                  <input type="checkbox" checked={active.recursive} onChange={(e) => patch({ recursive: e.target.checked })} className="accent-[var(--accent)]" />
                  {t("包含子目录")}
                </label>
                <label className="flex items-center gap-2 text-xs text-text">
                  <input type="checkbox" checked={active.removeEmptyDirectories} onChange={(e) => patch({ removeEmptyDirectories: e.target.checked })} className="accent-[var(--accent)]" />
                  {t("移除空目录")}
                </label>
                <label className="flex items-center gap-2 text-xs text-text">
                  <input type="checkbox" checked={active.sameFilesystem ?? false} onChange={(e) => patch({ sameFilesystem: e.target.checked })} className="accent-[var(--accent)]" />
                  {t("不跨挂载点")}
                </label>
              </div>
            </div>
          ) : (
            <div className="flex flex-col items-center justify-center gap-3 p-8 text-center text-text-secondary">
              <p className="text-xs">{t("还没有规则，添加一条开始自定义清理")}</p>
              <Button size="sm" onClick={addRule}>{t("添加规则")}</Button>
            </div>
          )}
        </div>

        <div className="mt-4 flex items-center justify-between gap-3">
          <label className="flex items-center gap-2 text-xs text-text-secondary">
            <input type="checkbox" checked={includeStandard} onChange={(e) => setIncludeStandard(e.target.checked)} className="accent-[var(--accent)]" />
            {t("同时执行标准扫描")}
          </label>
          <div className="flex gap-2">
            <Button onClick={onClose}>{t("取消")}</Button>
            <Button onClick={() => void persist(false)} disabled={saving || !dirty}>{t("保存")}</Button>
            <Button variant="primary" onClick={() => void persist(true)} disabled={saving || drafts.length === 0}>{t("保存并扫描")}</Button>
          </div>
        </div>
      </div>
    </Modal>
  );
}

/** Default preferences helper for callers that only need to persist rules. */
export { emptyPreferences };
