import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  Blocks,
  RefreshCw,
  Trash2,
  Link2,
  Link2Off,
  Copy,
  GitCompareArrows,
  FileWarning,
  Check,
  AlertTriangle,
  ChevronLeft,
  ChevronRight,
  Undo2,
  ArrowUpToLine,
  X,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { SkillInfo, SkillIssue, SkillTrashResult, SkillUpdate } from "@/services/types";
import { useSkillsStore } from "@/stores/skillsStore";
import { useSettingsStore } from "@/stores/settingsStore";
import {
  trashSkills,
  undoSkillTrash,
  openPath,
  checkSkillUpdates,
  cancelSkillUpdateCheck,
  upgradeSkills,
} from "@/services/api";
import { useToastStore } from "@/stores/toastStore";
import { SizeText } from "@/components/SizeText";
import { Button } from "@/components/Button";
import { Drawer } from "@/components/Drawer";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { Modal } from "@/components/Modal";
import { EmptyState } from "@/components/EmptyState";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { ToolPageShell, toolRowClass } from "@/components/ToolPageShell";
import { ScanState } from "@/components/ScanState";
import { Select } from "@/components/controls";
import { SkillCatalogButton } from "@/components/SkillCatalogModal";
import { SkillHistoryButton } from "@/components/SkillHistoryModal";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";
import { Hint } from "@/components/Hint";

/** 问题标记的图标与文案。 */
const ISSUE_META: Record<SkillIssue, { icon: LucideIcon; label: string; tone: string }> = {
  broken_link: { icon: Link2Off, label: "失效软链", tone: "text-destructive" },
  no_meta: { icon: FileWarning, label: "缺 SKILL.md", tone: "text-destructive" },
  duplicate: { icon: Copy, label: "重复副本", tone: "text-accent" },
  diverged: { icon: GitCompareArrows, label: "内容分叉", tone: "text-destructive" },
};

/** 目录名 → 展示名（取路径最后一段，~/.claude/skills → Claude）。 */
function dirLabel(dir: string): string {
  const seg = dir.split("/").filter(Boolean);
  const home = seg.indexOf("skills");
  return home > 0 ? seg[home - 1] : dir;
}

/** 单个技能行：勾选框 + 名称 + 元信息 + 问题/更新标记 + 打开目录。 */
function SkillRow({
  skill,
  checked,
  onToggle,
  onOpen,
  onOpenDetail,
  update,
  onUpgrade,
}: {
  skill: SkillInfo;
  checked: boolean;
  onToggle: (v: boolean) => void;
  onOpen: () => void;
  onOpenDetail: () => void;
  update?: SkillUpdate;
  onUpgrade?: () => void;
}) {
  const tt = useT();
  return (
    <div className={toolRowClass}>
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onToggle(e.target.checked)}
        aria-label={tt("选择技能 {name}", { name: skill.name })}
        className="focus-ring h-4 w-4 shrink-0 cursor-pointer accent-accent"
      />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          {skill.link ? (
            skill.linkValid ? (
              <Link2 size={14} className="shrink-0 text-text-muted" />
            ) : (
              <Link2Off size={14} className="shrink-0 text-destructive" />
            )
          ) : (
            <Blocks size={14} className="shrink-0 text-text-muted" />
          )}
          <Hint content={tt("查看详情")}><button
            type="button"
            onClick={onOpenDetail}
            className="focus-ring interactive truncate text-sm font-medium hover:text-accent"
          >
            {skill.name}
          </button></Hint>
          <span className="shrink-0 rounded-full bg-surface-2 px-2 py-0.5 text-2xs text-text-muted">
            {dirLabel(skill.dir)}
          </span>
          {skill.link && (
            <Hint content={skill.linkTarget}><span className="shrink-0 truncate font-mono text-2xs text-text-muted">
              → {skill.linkTarget}
            </span></Hint>
          )}
        </div>
        {skill.description && (
          <Hint content={skill.description}><div className="mt-0.5 truncate text-xs text-text-secondary">
            {skill.description}
          </div></Hint>
        )}
        <div className="mt-1 flex flex-wrap items-center gap-1.5">
          {skill.issues.map((iss) => {
            const meta = ISSUE_META[iss];
            if (!meta) return null;
            const Icon = meta.icon;
            return (
              <span key={iss} className={`inline-flex items-center gap-1 text-2xs ${meta.tone}`}>
                <Icon size={11} /> {tt(meta.label)}
              </span>
            );
          })}
          {!skill.link && skill.sizeBytes > 0 && (
            <span className="text-2xs text-text-muted">
              {formatBytes(skill.sizeBytes)} · {skill.fileCount} {tt("个文件")}
            </span>
          )}
          {skill.link && !skill.linkValid && (
            <span className="text-2xs text-destructive">{tt("目标不存在")}</span>
          )}
          {update?.status === "update" && (
            <span className="inline-flex items-center gap-1 rounded-full bg-accent/10 px-2 py-0.5 text-2xs text-accent">
              <ArrowUpToLine size={11} /> {tt("有更新")}
            </span>
          )}
          {update?.status === "update" && update.modified && (
            <span className="text-2xs text-destructive">{tt("本地有改动")}</span>
          )}
          {update?.status === "missing" && (
            <span className="text-2xs text-destructive">{tt("上游已删除")}</span>
          )}
          {update?.status === "error" && (
            <span className="text-2xs text-destructive">{tt("检查失败")}：{update.error}</span>
          )}
          {update && update.status !== "update" && update.modified && (
            <span className="text-2xs text-text-muted">{tt("本地有改动")}</span>
          )}
        </div>
      </div>
      {update?.status === "update" && onUpgrade && (
        <button
          type="button"
          onClick={onUpgrade}
          className="focus-ring interactive shrink-0 rounded-lg border border-accent/40 px-2 py-1 text-2xs text-accent hover:bg-accent/10"
        >
          {tt("升级")}
        </button>
      )}
      <Hint content={skill.path}><button
        type="button"
        onClick={onOpen}
        className="focus-ring interactive shrink-0 rounded-lg px-2 py-1 text-2xs text-text-muted hover:bg-surface-2 hover:text-text"
      >
        {tt("打开目录")}
      </button></Hint>
    </div>
  );
}

/** 技能详情抽屉：只读元信息，右侧滑入。长路径换行，超高时滚动。 */
function SkillDetailDrawer({ skill, onClose }: { skill: SkillInfo | null; onClose: () => void }) {
  const tt = useT();
  const rows: { label: string; value: ReactNode }[] = [];
  if (skill) {
    rows.push(
      { label: tt("路径"), value: <span className="break-all font-mono text-2xs">{skill.path}</span> },
      { label: tt("所在目录"), value: <span className="break-all font-mono text-2xs">{skill.dir}</span> },
      { label: tt("类型"), value: skill.link ? tt("软链") : tt("实体目录") },
    );
    if (skill.link) {
      rows.push(
        { label: tt("链接目标"), value: <span className="break-all font-mono text-2xs">{skill.linkTarget || "-"}</span> },
        {
          label: tt("链接状态"),
          value: skill.linkValid ? tt("有效") : <span className="text-destructive">{tt("目标不存在")}</span>,
        },
      );
    } else {
      rows.push({ label: tt("大小"), value: formatBytes(skill.sizeBytes) });
      rows.push({ label: tt("文件数"), value: String(skill.fileCount) });
    }
    if (skill.hash) {
      rows.push({ label: tt("哈希"), value: <span className="break-all font-mono text-2xs">{skill.hash}</span> });
    }
    if (skill.modified) rows.push({ label: tt("修改时间"), value: skill.modified });
    if (skill.installedAt) rows.push({ label: tt("安装时间"), value: skill.installedAt });
  }

  return (
    <Drawer
      open={!!skill}
      onClose={onClose}
      title={skill ? (
        <BreadcrumbBack parent={tt("nav.skills")} current={skill.name} onBack={onClose} size={12} />
      ) : tt("技能详情")}
    >
      {skill && (
        <div>
          <p className="text-2xs text-text-muted">{dirLabel(skill.dir)}</p>
          {skill.description && (
            <p className="mt-3 rounded-lg bg-surface-2 p-3 text-xs leading-normal text-text-secondary">
              {skill.description}
            </p>
          )}
          {(skill.issues ?? []).length > 0 && (
            <div className="mt-3 flex flex-wrap gap-2">
              {(skill.issues ?? []).map((iss) => {
                const meta = ISSUE_META[iss];
                if (!meta) return null;
                const Icon = meta.icon;
                return (
                  <span key={iss} className={`inline-flex items-center gap-1 text-2xs ${meta.tone}`}>
                    <Icon size={12} /> {tt(meta.label)}
                  </span>
                );
              })}
            </div>
          )}
          <dl className="mt-4 grid grid-cols-[76px_minmax(0,1fr)] gap-x-3 gap-y-2 text-xs">
            {rows.map((r) => (
              <div key={r.label} className="contents">
                <dt className="text-text-muted">{r.label}</dt>
                <dd className="min-w-0 text-text">{r.value}</dd>
              </div>
            ))}
          </dl>
          <div className="mt-5 flex justify-end border-t border-border pt-4">
            <Button variant="secondary" size="sm" icon={Blocks} onClick={() => void openPath(skill.dir)}>
              {tt("打开目录")}
            </Button>
          </div>
        </div>
      )}
    </Drawer>
  );
}

/**
 * 技能页：清单 + 问题/更新标记 + 添加、版本历史、检查更新与安全移除。
 * 移除一律经系统回收站，可从「本次移除结果」撤销。
 */
export function SkillsView() {
  const tt = useT();
  const { list, loading, error, load } = useSkillsStore();
  const settings = useSettingsStore((s) => s.settings);
  const showToast = useToastStore((s) => s.show);

  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [cleaning, setCleaning] = useState(false);
  const [lastResult, setLastResult] = useState<SkillTrashResult | null>(null);
  const [undoing, setUndoing] = useState(false);
  const [pageSize, setPageSize] = useState(20);
  const [page, setPage] = useState(1);
  const [detailSkill, setDetailSkill] = useState<SkillInfo | null>(null);
  // 更新检查：path → 状态；upgradeAsk 控制升级确认弹窗。
  const [updates, setUpdates] = useState<Record<string, SkillUpdate>>({});
  const [checking, setChecking] = useState(false);
  const checkCancelled = useRef(false);
  const [upgradeAsk, setUpgradeAsk] = useState(false);
  const [upgrading, setUpgrading] = useState(false);

  // 功能开关关闭时不请求清单（后端同样会返回空清单，双保险）。
  const enabled = settings.skillsManagement !== false;

  useEffect(() => {
    if (enabled) void load();
  }, [enabled, load]);

  const skills = list?.skills ?? [];
  const totalBytes = list?.totalBytes ?? 0;
  const totalPages = Math.max(1, Math.ceil(skills.length / pageSize));
  const currentPage = Math.min(page, totalPages);
  const pageSkills = skills.slice((currentPage - 1) * pageSize, currentPage * pageSize);
  const selectedPaths = useMemo(() => skills.filter((s) => selected.has(s.path)), [skills, selected]);
  const selectedBytes = selectedPaths.reduce((a, s) => a + (s.link ? 0 : s.sizeBytes), 0);
  const upgradable = useMemo(
    () => Object.values(updates).filter((u) => u.status === "update"),
    [updates],
  );

  const toggle = (path: string, v: boolean) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (v) next.add(path);
      else next.delete(path);
      return next;
    });
  };
  const toggleAll = (v: boolean) => {
    setSelected(v ? new Set(skills.map((s) => s.path)) : new Set());
  };
  const allChecked = skills.length > 0 && selected.size === skills.length;

  const runTrash = async () => {
    setCleaning(true);
    try {
      const result = await trashSkills([...selected]);
      setLastResult(result);
      setConfirmOpen(false);
      setSelected(new Set());
      if (result.deletedCount > 0) {
        showToast(tt("已移除 {n} 项，可从回收站还原", { n: result.deletedCount }));
      } else if (result.failedCount > 0) {
        showToast(tt("移除失败，见逐项原因"), "error");
      } else {
        showToast(tt("没有项被移除"), "info");
      }
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setCleaning(false);
    }
  };

  const runUndo = async () => {
    if (!lastResult?.taskID) return;
    setUndoing(true);
    try {
      const ok = await undoSkillTrash(lastResult.taskID);
      showToast(ok ? tt("已从回收站还原") : tt("还原失败：回收站可能已被清空"), ok ? "success" : "error");
      if (ok) {
        setLastResult(null);
        await load();
      }
    } finally {
      setUndoing(false);
    }
  };

  // 检查更新：对比各技能来源的上游 tree 哈希，结果缓存在本页内。
  // silent=true 用于自动检查：全部已是最新时不弹提示，只靠行内徽章表达。
  const runCheck = async (silent = false) => {
    checkCancelled.current = false;
    setChecking(true);
    try {
      const found = await checkSkillUpdates();
      if (checkCancelled.current) return; // 用户中断：丢弃本次结果，保留上次列表
      const map: Record<string, SkillUpdate> = {};
      for (const u of found) map[u.path] = u;
      setUpdates(map);
      const n = found.filter((u) => u.status === "update").length;
      if (n > 0) {
        showToast(tt("发现 {n} 个可更新技能", { n }), "success");
      } else if (!silent) {
        showToast(tt("所有技能均已是最新"), "info");
      }
    } catch (e) {
      if (!checkCancelled.current) showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setChecking(false);
    }
  };

  const doCancelCheck = () => {
    checkCancelled.current = true;
    void cancelSkillUpdateCheck();
    setChecking(false); // 立即回到 idle，不等待后端 goroutine 结束
    showToast(tt("检查已取消"), "info");
  };

  // 自动检查更新（设置开关，默认开）：清单就绪后静默检查一次。
  const autoCheck = settings.skillsAutoCheckUpdates !== false;
  const autoChecked = useRef(false);
  useEffect(() => {
    if (!enabled || !autoCheck || loading || autoChecked.current) return;
    autoChecked.current = true;
    void runCheck(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [enabled, autoCheck, loading]);

  // 升级：确认弹窗内的技能一律覆盖本地改动（弹窗本身即为确认）。
  const runUpgrade = async () => {
    if (upgradable.length === 0) return;
    setUpgrading(true);
    try {
      const results = await upgradeSkills(upgradable.map((u) => ({ path: u.path, force: true })));
      const okCount = results.filter((r) => !r.error).length;
      setUpdates((prev) => {
        const next = { ...prev };
        for (const r of results) {
          if (!r.error && next[r.path]) {
            next[r.path] = { ...next[r.path], status: "current", modified: false, local: r.tree ?? next[r.path].local };
          }
        }
        return next;
      });
      setUpgradeAsk(false);
      showToast(okCount > 0 ? tt("已升级 {n} 项", { n: okCount }) : tt("升级失败，见逐项原因"), okCount > 0 ? "success" : "error");
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setUpgrading(false);
    }
  };

  if (!enabled) {
    return (
      <EmptyState
        title={tt("技能管理未开启")}
        description={tt("开启后，这里会列出各 AI 工具技能目录中的技能。也可在设置的「AI 工具」分区调整扫描目录。")}
        actionLabel={tt("启用技能管理")}
        onAction={() => useSettingsStore.getState().update("skillsManagement", true)}
      />
    );
  }

  if (error) {
    return (
      <div className="flex flex-1 items-center justify-center">
        <div className="card max-w-md p-6 text-center text-sm text-destructive">{error}</div>
      </div>
    );
  }

  return <>
    <ToolPageShell
      title={tt("技能")}
      subtitle={loading
        ? <ScanState tone="inline" title={tt("正在扫描技能目录…")} />
        : tt("{n} 个技能 · 共 {size}（软链不计入）", { n: skills.length, size: formatBytes(totalBytes) })}
      actions={<>
        {lastResult?.undoable && (
          <Button variant="ghost" icon={Undo2} size="sm" spinning={undoing} disabled={undoing} onClick={() => void runUndo()}>
            {undoing ? tt("撤销中…") : tt("撤销上次移除")}
          </Button>
        )}
        <SkillCatalogButton disabled={loading} onChanged={() => load()} />
        <SkillHistoryButton onChanged={() => load()} />
        {checking && (
          <Button variant="secondary" icon={X} size="sm" onClick={doCancelCheck}>{tt("取消检查")}</Button>
        )}
        <Button
          variant="secondary"
          icon={RefreshCw}
          size="sm"
          spinning={checking}
          disabled={checking}
          onClick={() => void runCheck()}
        >
          {upgradable.length > 0 ? tt("检查更新 ({n})", { n: upgradable.length }) : tt("检查更新")}
        </Button>
        {upgradable.length > 0 && (
          <Button variant="primary" icon={ArrowUpToLine} size="sm" onClick={() => setUpgradeAsk(true)}>
            {tt("升级 ({n})", { n: upgradable.length })}
          </Button>
        )}
        {(loading || skills.length > 0) && (
          <Button variant="primary" icon={RefreshCw} size="sm" disabled={loading} onClick={() => void load()}>
            {tt("重新扫描")}
          </Button>
        )}
      </>}
      toolbar={<div className="flex w-full items-center justify-between gap-3">
        <label className="flex w-fit cursor-pointer items-center gap-2 text-xs text-text-secondary">
          <input
            type="checkbox"
            checked={allChecked}
            onChange={(e) => toggleAll(e.target.checked)}
            className="focus-ring h-4 w-4 cursor-pointer accent-accent"
          />
          {tt("全选")}
          <span className="tabular text-2xs text-text-muted">({selected.size}/{skills.length})</span>
        </label>
        <span className="hidden text-2xs text-text-muted lg:inline">
          {tt("软链只移除链接本身，不动目标；实体目录若被其他技能目录引用，建议先处理引用再移除。所有移除进系统回收站，可撤销。")}
        </span>
      </div>}
      footer={<>
        <div className="flex items-center gap-2 text-xs text-text-muted">
          <Select
            value={String(pageSize)}
            onChange={(v) => { setPageSize(Number(v)); setPage(1); }}
            options={[10, 20, 50, 100].map((n) => ({ value: String(n), label: String(n) }))}
            label={tt("每页显示数量")}
          />
          <span className="tabular">{skills.length === 0 ? 0 : (currentPage - 1) * pageSize + 1}-{Math.min(currentPage * pageSize, skills.length)} / {skills.length}</span>
          <Button variant="ghost" size="sm" icon={ChevronLeft} disabled={currentPage <= 1} onClick={() => setPage(currentPage - 1)} aria-label={tt("上一页")} />
          <span className="tabular">{currentPage} / {totalPages}</span>
          <Button variant="ghost" size="sm" icon={ChevronRight} disabled={currentPage >= totalPages} onClick={() => setPage(currentPage + 1)} aria-label={tt("下一页")} />
        </div>
        <div className="flex items-center gap-3">
          <span className="text-xs text-text-muted">{tt("已选中")} <strong className="tabular text-text">{selected.size}</strong> {tt("项")}{selectedBytes > 0 && ` · ${formatBytes(selectedBytes)}`}</span>
          <Button variant="danger" icon={Trash2} disabled={selected.size === 0 || cleaning} onClick={() => setConfirmOpen(true)}>
            {tt("移到回收站")}
          </Button>
        </div>
      </>}
    >
      {loading ? (
        <ScanState title={tt("正在扫描技能目录")} description={tt("读取各 AI 工具的技能与版本信息")} rows={5} />
      ) : skills.length === 0 ? (
        <ToolEmptyState
          title={tt("没有找到技能")}
          description={tt("扫描目录可在设置的「AI 工具」分区调整")}
          action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("重新扫描")}</Button>}
        />
      ) : (
        pageSkills.map((s) => (
          <SkillRow
            key={s.path}
            skill={s}
            checked={selected.has(s.path)}
            onToggle={(v) => toggle(s.path, v)}
            onOpen={() => void openPath(s.dir)}
            onOpenDetail={() => setDetailSkill(s)}
            update={updates[s.path]}
            onUpgrade={() => setUpgradeAsk(true)}
          />
        ))
      )}

      {/* 移除完成后的逐项结果摘要（轻量，常驻底部）。 */}
      {lastResult && (lastResult.failedCount > 0 || lastResult.skippedCount > 0) && (
        <div className="card mx-5 my-4 p-4">
          <div className="mb-2 flex items-center gap-1.5 text-sm">
            <AlertTriangle size={14} className="text-destructive" />
            {tt("移除结果：{d} 项成功，{s} 项跳过，{f} 项失败", {
              d: lastResult.deletedCount,
              s: lastResult.skippedCount,
              f: lastResult.failedCount,
            })}
          </div>
          <div className="space-y-1">
            {lastResult.items
              .filter((i) => i.status !== "deleted")
              .slice(0, 8)
              .map((i, idx) => (
                <div key={`${i.path}-${idx}`} className="flex items-center gap-2 text-xs">
                  {i.status === "skipped" ? (
                    <ChevronRight size={12} className="text-text-muted" />
                  ) : (
                    <Check size={12} className={i.status === "failed" ? "text-destructive" : "text-regenerable"} />
                  )}
                  <Hint content={i.path}><span className="truncate font-mono text-2xs">
                    {i.path}
                  </span></Hint>
                  <span className="shrink-0 text-2xs text-text-muted">{i.note}</span>
                </div>
              ))}
          </div>
        </div>
      )}

      {/* 升级确认弹窗：列出待升级技能；有本地改动的行单独提示将覆盖。 */}
      <Modal
        open={upgradeAsk}
        onClose={() => !upgrading && setUpgradeAsk(false)}
        label={tt("确认升级")}
        initialFocusSelector="[data-upgrade-cancel]"
      >
        <div className="text-sm font-medium">{tt("确认升级")}</div>
        <p className="mt-1.5 text-xs text-text-secondary">{tt("以下 {n} 个技能将更新到上游最新版本：", { n: upgradable.length })}</p>
        <div className="mt-3 max-h-56 space-y-1.5 overflow-auto">
          {upgradable.map((u) => (
            <div key={u.path} className="flex items-center justify-between gap-3 rounded-lg bg-surface-2 px-3 py-2">
              <div className="min-w-0">
                <div className="truncate text-xs font-medium">{u.name}</div>
                <Hint content={u.origin.repo}><div className="truncate font-mono text-2xs text-text-muted">
                  {u.origin.repo}
                  {u.modified && <span className="ml-1.5 text-destructive">{tt("本地有改动，将覆盖")}</span>}
                </div></Hint>
              </div>
            </div>
          ))}
        </div>
        <div className="mt-4 flex items-center justify-end gap-2">
          <Button variant="ghost" size="sm" data-upgrade-cancel disabled={upgrading} onClick={() => setUpgradeAsk(false)}>
            {tt("取消")}
          </Button>
          <Button variant="primary" size="sm" icon={ArrowUpToLine} spinning={upgrading} disabled={upgrading} onClick={() => void runUpgrade()}>
            {upgrading ? tt("升级中…") : tt("覆盖并升级 ({n})", { n: upgradable.length })}
          </Button>
        </div>
      </Modal>
    </ToolPageShell>

    {/* Drawer 不走 Portal，父级 .scroll-fade 的 mask-image 会裁剪 fixed 定位；
        与 UninstallView 一致，抽屉挂在 ToolPageShell 外层。 */}
    {/* 确认抽屉：列出将移除的技能（与主清理清单同款交互）。 */}
    <Drawer
      open={confirmOpen}
      onClose={() => setConfirmOpen(false)}
      title={tt("确认移除技能")}
    >
      <div className="flex h-full flex-col">
        <div className="border-b border-border px-5 py-4 text-sm text-text-secondary">
          {tt("以下 {n} 项将移入系统回收站（可撤销）：", { n: selectedPaths.length })}
        </div>
        <div className="min-h-0 flex-1 overflow-auto px-2">
          {selectedPaths.map((s) => (
            <div key={s.path} className="flex items-center justify-between gap-3 border-b border-border px-3 py-2.5 last:border-b-0">
              <div className="min-w-0">
                <div className="truncate text-sm">{s.name}</div>
                <Hint content={s.path}><div className="truncate text-2xs text-text-muted">
                  {s.path}
                </div></Hint>
              </div>
              <div className="flex shrink-0 items-center gap-2 text-2xs text-text-muted">
                {s.link && <span>{tt("软链")}</span>}
                {!s.link && s.sizeBytes > 0 && <SizeText bytes={s.sizeBytes} />}
              </div>
            </div>
          ))}
        </div>
        <div className="flex items-center justify-between gap-3 border-t border-border p-4">
          <div className="flex items-center gap-1.5 text-2xs text-text-muted">
            <AlertTriangle size={12} />
            {tt("移除后相应工具不再加载这些技能")}
          </div>
          <div className="flex items-center gap-2">
            <Button variant="ghost" onClick={() => setConfirmOpen(false)}>
              {tt("取消")}
            </Button>
            <Button variant="primary" icon={Trash2} disabled={cleaning} onClick={() => void runTrash()}>
              {cleaning ? tt("移除中…") : tt("移到回收站")}
              {selectedBytes > 0 && ` · ${formatBytes(selectedBytes)}`}
            </Button>
          </div>
        </div>
      </div>
    </Drawer>

    <SkillDetailDrawer skill={detailSkill} onClose={() => setDetailSkill(null)} />
  </>;
}
