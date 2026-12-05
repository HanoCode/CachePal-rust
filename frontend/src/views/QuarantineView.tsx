import { useCallback, useEffect, useMemo, useState } from "react";
import { ArchiveRestore, ChevronDown, ChevronRight, Loader2, RefreshCw, ShieldCheck, Trash2 } from "lucide-react";
import { Button } from "@/components/Button";
import { Drawer } from "@/components/Drawer";
import { SizeText } from "@/components/SizeText";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { ToolPageShell, toolRowBase, toolTabClass } from "@/components/ToolPageShell";
import { ScanState } from "@/components/ScanState";
import { useT } from "@/lib/i18n";
import { useToastStore } from "@/stores/toastStore";
import {
  confirmQuarantine,
  executeQuarantine,
  fetchQuarantineList,
  fetchQuarantinePreview,
  prepareQuarantine,
  purgeQuarantine,
  restoreQuarantine,
  type QuarantineConfirmDTO,
  type QuarantineGroupDTO,
  type QuarantineListDTO,
  type QuarantinePlanDTO,
  type QuarantinePreviewDTO,
  type QuarantineSessionDTO,
} from "@/services/api";
import { Hint } from "@/components/Hint";

type QuarantineTab = "sessions" | "archived" | "trash";

/** agent id → 显示名；未登记的原样输出。 */
const AGENT_LABELS: Record<string, string> = {
  claude: "Claude Code",
  codex: "Codex",
  workbuddy: "WorkBuddy",
  qoder: "Qoder",
  "workbuddy-ai": "WorkBuddy AI",
  codebuddy: "CodeBuddy",
};
function agentLabel(id: string): string {
  return AGENT_LABELS[id] ?? id;
}

/** 新发现的 agent 不全文扫描，消息数为 -1，展示「未统计」。 */
function messageLabel(n: number, tt: (k: string, p?: Record<string, string | number>) => string): string {
  return n < 0 ? tt("消息数未统计") : tt("{n} 条消息", { n });
}

/** Agent 筛选行：下划线选中态，区别于顶部页签的胶囊态；固定区横向滚动时保持不换行。 */
function agentTabClass(active: boolean): string {
  return `relative shrink-0 whitespace-nowrap border-b-2 px-3 py-2 text-xs transition-colors ${
    active ? "border-accent font-medium text-accent" : "border-transparent text-text-secondary hover:text-text"
  }`;
}

/**
 * 会话归档页（vibe-coding 设计 §2.1 / §3.2）。
 *
 * 会话是不可再生高价值数据：本页所有移动都先出结构化清单，用户显式勾选后
 * 拿到绑定 digest 与过期时间的确认 token，后端 Execute 再次校验才移动。
 * 聚合视图只是认知辅助（可展开回精确会话），不是内容去重。
 *
 * 三个入口：本机会话（发现 + 勾选归档）、归档区（可恢复/清除）、回收站（purged 审计记录）。
 */
export function QuarantineView() {
  const tt = useT();
  const showToast = useToastStore((s) => s.show);
  const [tab, setTab] = useState<QuarantineTab>("sessions");
  const [preview, setPreview] = useState<QuarantinePreviewDTO | null>(null);
  const [list, setList] = useState<QuarantineListDTO | null>(null);
  const [loading, setLoading] = useState(false);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [plan, setPlan] = useState<QuarantinePlanDTO | null>(null);
  const [token, setToken] = useState<QuarantineConfirmDTO | null>(null);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [running, setRunning] = useState(false);
  const [permanentId, setPermanentId] = useState<string | null>(null);
  const [forcePurge, setForcePurge] = useState(false);
  const [agentFilter, setAgentFilter] = useState<string | null>(null);
  const [query, setQuery] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [p, l] = await Promise.all([fetchQuarantinePreview(0), fetchQuarantineList()]);
      setPreview(p);
      setList(l);
      setSelected(new Set());
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setLoading(false);
    }
  }, [showToast]);

  useEffect(() => {
    void load();
  }, [load]);

  const sessions = useMemo(() => preview?.sessions ?? [], [preview]);
  const allGroups = useMemo(() => preview?.groups ?? [], [preview]);

  /** Agent 计数从发现结果现算，不依赖后端聚合字段。 */
  const agentCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const s of sessions) counts.set(s.agent, (counts.get(s.agent) ?? 0) + 1);
    return [...counts.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  }, [sessions]);

  /** 先按 agent、再按搜索词过滤到精确会话；组只保留有可见会话的。 */
  const { visibleSessions, visibleGroups, ungroupedSessions } = useMemo(() => {
    const q = query.trim().toLowerCase();
    const match = (s: QuarantineSessionDTO) => {
      if (agentFilter && s.agent !== agentFilter) return false;
      if (!q) return true;
      return [s.title, s.project, s.id, s.agent].some((v) => (v ?? "").toLowerCase().includes(q));
    };
    const ids = new Set(sessions.filter(match).map((s) => s.id));
    const groups: QuarantineGroupDTO[] = allGroups
      .map((g) => ({ ...g, sessionIds: (g.sessionIds ?? []).filter((id) => ids.has(id)) }))
      .filter((g) => g.sessionIds.length > 0);
    const grouped = new Set(groups.flatMap((g) => g.sessionIds));
    return {
      visibleSessions: [...ids].map((id) => sessions.find((s) => s.id === id)!).filter(Boolean),
      visibleGroups: groups,
      ungroupedSessions: sessions.filter((s) => ids.has(s.id) && !grouped.has(s.id)),
    };
  }, [sessions, allGroups, agentFilter, query]);

  const archivedEntries = useMemo(
    () => (list?.entries ?? []).filter((e) => e.state === "quarantined"),
    [list],
  );
  const trashedEntries = useMemo(
    () => (list?.entries ?? []).filter((e) => e.state === "purged"),
    [list],
  );

  const toggleSelect = (id: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  /** 展开 / 折叠只改展开态，不碰勾选。 */
  const toggleExpanded = (groupId: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(groupId)) next.delete(groupId);
      else next.add(groupId);
      return next;
    });
  };

  /** 组级勾选 = 全选 / 取消该组全部会话；部分选中时先补全选。 */
  const toggleGroupSelection = (ids: string[]) => {
    setSelected((prev) => {
      const next = new Set(prev);
      const allIn = ids.length > 0 && ids.every((id) => next.has(id));
      if (allIn) ids.forEach((id) => next.delete(id));
      else ids.forEach((id) => next.add(id));
      return next;
    });
  };

  /** 生成清单 → 确认 token → 打开确认抽屉。三步分离，执行前用户始终看得到路径。 */
  const openConfirm = useCallback(async () => {
    if (selected.size === 0) return;
    setRunning(true);
    try {
      const p = await prepareQuarantine(0);
      setPlan(p);
      const ids = [...selected].filter((id) => (p.items ?? []).some((it) => it.sessionId === id && !it.blocked));
      if (ids.length === 0) {
        showToast(tt("所选会话均不可归档（受保护或路径变化）"), "error");
        return;
      }
      const c = await confirmQuarantine(p.planId, ids);
      setToken(c);
      setConfirmOpen(true);
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setRunning(false);
    }
  }, [selected, showToast, tt]);

  const runExecute = useCallback(async () => {
    if (!token) return;
    setRunning(true);
    try {
      const res = await executeQuarantine(token);
      setConfirmOpen(false);
      setToken(null);
      if (res.err) {
        showToast(res.err, "error");
      } else {
        const ok = (res.results ?? []).filter((r) => !r.err).length;
        const failed = (res.results ?? []).filter((r) => r.err).length;
        if (ok > 0) showToast(tt("已归档 {n} 个会话，数据只保存在本机", { n: ok }));
        if (failed > 0) showToast(tt("{n} 个会话归档失败，见逐项原因", { n: failed }), "error");
      }
      await load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setRunning(false);
    }
  }, [token, load, showToast, tt]);

  const runRestore = useCallback(
    async (entryId: string) => {
      setRunning(true);
      try {
        const res = await restoreQuarantine(entryId);
        showToast(res.ok ? tt("已恢复，文件内容校验通过") : tt(res.err || "恢复失败"), res.ok ? "success" : "error");
        await load();
      } catch (e) {
        showToast(e instanceof Error ? e.message : String(e), "error");
      } finally {
        setRunning(false);
      }
    },
    [load, showToast, tt],
  );

  const runPurge = useCallback(
    async (entryId: string, mode: "trash" | "permanent") => {
      setRunning(true);
      try {
        const res = await purgeQuarantine(entryId, mode, mode === "permanent", forcePurge);
        if (res.ok) {
          setPermanentId(null);
          setForcePurge(false);
          showToast(mode === "trash" ? tt("已移入回收站") : tt("已永久清除"));
        } else {
          showToast(tt(res.err || "清除失败"), "error");
        }
        await load();
      } catch (e) {
        showToast(e instanceof Error ? e.message : String(e), "error");
      } finally {
        setRunning(false);
      }
    },
    [forcePurge, load, showToast, tt],
  );

  return (
    <>
      <ToolPageShell
        title={tt("会话归档")}
        subtitle={
          <span className="inline-flex items-center gap-1.5">
            <ShieldCheck size={13} aria-hidden />
            {preview?.boundary ?? tt("会话数据只在本机内移动和保存，不会上传或离开本机，除非你显式导出。")}
          </span>
        }
        actions={
          (loading || (tab === "sessions"
            ? visibleGroups.length > 0 || ungroupedSessions.length > 0
            : tab === "archived" ? archivedEntries.length > 0 : trashedEntries.length > 0)) && (
            <Button variant="primary" size="sm" icon={RefreshCw} spinning={loading} onClick={() => void load()} disabled={loading}>
              {tt("刷新")}
            </Button>
          )
        }
        toolbar={
          <>
            <button className={toolTabClass(tab === "sessions")} onClick={() => setTab("sessions")}>
              {tt("本机会话")} ({sessions.length})
            </button>
            <button className={toolTabClass(tab === "archived")} onClick={() => setTab("archived")}>
              {tt("归档区")} ({archivedEntries.length})
            </button>
            <button className={toolTabClass(tab === "trash")} onClick={() => setTab("trash")}>
              {tt("回收站")} ({trashedEntries.length})
            </button>
            {tab === "sessions" && (
              <>
                <input
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={tt("搜索标题、项目或会话 ID")}
                  aria-label={tt("搜索标题、项目或会话 ID")}
                  className="ml-auto h-8 w-52 shrink-0 rounded-md border border-border bg-surface px-2 text-xs outline-none focus:border-accent"
                />
                <div className="w-full" />
                <div className="flex w-full min-w-0 items-center gap-2 overflow-x-auto">
                  <button className={agentTabClass(agentFilter === null)} onClick={() => setAgentFilter(null)}>
                    {tt("全部 Agent")} ({sessions.length})
                  </button>
                  {agentCounts.map(([agent, count]) => (
                    <button key={agent} className={agentTabClass(agentFilter === agent)} onClick={() => setAgentFilter(agent)}>
                      {agentLabel(agent)} ({count})
                    </button>
                  ))}
                </div>
              </>
            )}
          </>
        }
        divided={false}
        footer={
          tab === "sessions" ? (
            <div className="flex w-full items-center justify-between gap-3">
              <span className="text-xs text-text-muted">
                {selected.size > 0
                  ? tt("已选 {n} 个会话 · 将先生成清单再确认", { n: selected.size })
                  : tt("归档保留 {n} 天 · 到期只提示不自动删除", { n: plan?.retentionDays ?? 30 })}
              </span>
              <Button variant="primary" size="sm" disabled={selected.size === 0 || running} onClick={() => void openConfirm()}>
                {tt("生成归档清单")}
              </Button>
            </div>
          ) : null
        }
      >
        {loading ? (
          <QuarantineScanState tt={tt} />
        ) : tab === "sessions" ? (
          <>
            {!loading && sessions.length > 0 && (
              <AIAnalysisCard
                mode="items"
                domain="quarantine"
                items={sessions.slice(0, 60).map((s) => ({
                  id: s.id,
                  name: s.title || s.id,
                  category: s.agent || "session",
                  sizeBytes: s.totalBytes,
                  itemCount: s.messageCount ?? 1,
                  risk: "confirm",
                  selectable: false,
                }))}
                compact
                onAdvice={(advice) => {
                  if (advice.action === "run_scan") {
                    void load();
                  } else if (advice.action === "show_details" || advice.action === "navigate_to") {
                    // 定位会话：展开其所属分组让内容可见。
                    const group = allGroups.find((g) => (g.sessionIds ?? []).includes(advice.target));
                    if (group) setExpanded((prev) => new Set(prev).add(group.groupId));
                  }
                }}
              />
            )}
            {visibleGroups.length === 0 && ungroupedSessions.length === 0 ? (
            <ToolEmptyState
              title={tt("未发现 AI 会话")}
              description={tt("本机尚未检测到 Claude / Codex / WorkBuddy / Qoder 会话记录。")}
              action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("刷新")}</Button>}
            />
            ) : (
              <div className="divide-y divide-border/70">
                {visibleGroups.map((g) => (
                  <GroupRow
                    key={g.groupId}
                    group={g}
                    expanded={expanded.has(g.groupId)}
                    onToggleExpand={() => toggleExpanded(g.groupId)}
                    onToggleSelect={() => toggleGroupSelection(g.sessionIds ?? [])}
                    sessions={visibleSessions.filter((s) => (g.sessionIds ?? []).includes(s.id))}
                    selected={selected}
                    onSelect={toggleSelect}
                    tt={tt}
                  />
                ))}
                {ungroupedSessions.map((s) => (
                  <SessionRow key={s.id} session={s} selected={selected.has(s.id)} onSelect={() => toggleSelect(s.id)} tt={tt} />
                ))}
              </div>
            )}
          </>
        ) : tab === "archived" ? (
          archivedEntries.length === 0 ? (
            <ToolEmptyState
              title={tt("归档区为空")}
              description={tt("被归档的会话会显示在这里，可在保留期内恢复。")}
              action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("刷新")}</Button>}
            />
          ) : (
            <div className="divide-y divide-border/70">
              {archivedEntries.map((e) => (
                <EntryRow
                  key={e.entryId}
                  entry={e}
                  tt={tt}
                  actions={
                    <div className="flex shrink-0 items-center gap-1.5 pl-3">
                      <Button size="sm" icon={ArchiveRestore} disabled={running} onClick={() => void runRestore(e.entryId)}>
                        {tt("恢复")}
                      </Button>
                      <Button size="sm" icon={Trash2} disabled={running} onClick={() => void runPurge(e.entryId, "trash")}>
                        {tt("移入回收站")}
                      </Button>
                      <Button size="sm" variant="danger" disabled={running} onClick={() => setPermanentId(e.entryId)}>
                        {tt("永久清除")}
                      </Button>
                    </div>
                  }
                />
              ))}
            </div>
          )
        ) : trashedEntries.length === 0 ? (
          <ToolEmptyState
            title={tt("回收站为空")}
            description={tt("已移入系统回收站的会话会显示在这里，可从系统回收站找回；本页不提供恢复操作。")}
            action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("刷新")}</Button>}
          />
        ) : (
          <div className="divide-y divide-border/70">
            {trashedEntries.map((e) => (
              <EntryRow key={e.entryId} entry={e} tt={tt} />
            ))}
          </div>
        )}
      </ToolPageShell>

      {/* 确认清单抽屉：挂在 ToolPageShell 外层，规避 scroll-fade mask 裁剪 fixed 定位 */}
      <Drawer
        open={confirmOpen}
        onClose={() => {
          setConfirmOpen(false);
          setToken(null);
        }}
        title={tt("确认归档清单")}
        initialFocusSelector='[data-q-confirm-cancel]'
      >
        <div className="space-y-4">
          <div className="rounded-lg border border-border bg-surface-2/60 p-3 text-xs leading-relaxed text-text-muted">
            {plan?.boundary}
          </div>
          <div className="text-xs text-text-muted">
            {tt("保留 {n} 天 · 确认有效期 15 分钟 · 数据只在本机移动", { n: plan?.retentionDays ?? 30 })}
          </div>
          <ul className="space-y-2">
            {(plan?.items ?? [])
              .filter((it) => (token?.sessionIds ?? []).includes(it.sessionId))
              .map((it) => (
                <li key={it.sessionId} className="rounded-lg border border-border p-3">
                  <div className="flex items-center justify-between gap-2 text-sm">
                    <span className="truncate font-medium">{agentLabel(it.agent)} · {it.project || it.sessionId}</span>
                    <SizeText bytes={it.totalBytes} />
                  </div>
                  <div className="mt-1 text-2xs text-text-muted">{tt("{n} 个文件", { n: it.fileCount })} · {messageLabel(it.messageCount, tt)}</div>
                  <ul className="mt-2 space-y-0.5 font-mono text-2xs text-text-muted">
                    {(it.artifacts ?? []).map((p) => (
                      <li key={p} className="truncate">{p}</li>
                    ))}
                  </ul>
                  {it.indexRefs && it.indexRefs.length > 0 && (
                    <div className="mt-2 text-2xs text-accent">
                      {tt("共享索引不移动（可能暂时指向缺失文件，恢复后一致）")}
                    </div>
                  )}
                </li>
              ))}
          </ul>
          <div className="flex justify-end gap-2 pt-2">
            <Button
              size="sm"
              data-q-confirm-cancel
              onClick={() => {
                setConfirmOpen(false);
                setToken(null);
              }}
            >
              {tt("取消")}
            </Button>
            <Button variant="primary" size="sm" icon={running ? Loader2 : undefined} spinning={running} disabled={running} onClick={() => void runExecute()}>
              {tt("确认归档")}
            </Button>
          </div>
        </div>
      </Drawer>

      {/* 永久清除二次确认 */}
      <Drawer open={permanentId !== null} onClose={() => { setPermanentId(null); setForcePurge(false); }} title={tt("永久清除确认")}>
        <div className="space-y-4 text-sm">
          <p className="text-destructive font-medium">{tt("此操作不可撤销，数据将被永久删除。")}</p>
          <p className="text-xs text-text-muted">
            {tt("如仅需常规处理，请关闭本页并改用「移入回收站」。")}
          </p>
          <label className="flex items-center gap-2 text-xs">
            <input type="checkbox" checked={forcePurge} onChange={(e) => setForcePurge(e.target.checked)} />
            {tt("条目尚未到期，仍要强制永久清除")}
          </label>
          <div className="flex justify-end gap-2">
            <Button size="sm" onClick={() => { setPermanentId(null); setForcePurge(false); }}>{tt("取消")}</Button>
            <Button variant="danger" size="sm" disabled={running} onClick={() => permanentId && void runPurge(permanentId, "permanent")}>
              {tt("永久清除")}
            </Button>
          </div>
        </div>
      </Drawer>
    </>
  );
}

/**
 * 会话归档扫描态：统一走 ScanState，骨架用 list 排版对齐真实会话列表，
 * 扫描结束时版面不跳变。
 */
function QuarantineScanState({ tt }: { tt: (k: string, p?: Record<string, string | number>) => string }) {
  return (
    <ScanState
      title={tt("正在扫描本机会话")}
      description={tt("正在读取 Claude / Codex / WorkBuddy / Qoder 的会话目录与归档记录")}
      rows={6}
    />
  );
}

function StateBadge({ state, expired, tt }: { state: string; expired: boolean; tt: (k: string) => string }) {
  const label = state === "quarantined" ? (expired ? tt("已到期") : tt("归档中")) : state === "restored" ? tt("已恢复") : state === "purged" ? tt("系统回收站") : tt("失败");
  const cls = expired || state === "failed" ? "text-destructive" : state === "quarantined" ? "text-accent" : "text-text-muted";
  return <span className={`rounded-full border border-border px-1.5 py-0.5 text-2xs ${cls}`}>{label}</span>;
}

/** 归档区 / 回收站共用行。回收站无 actions（后端 Restore 只接受 quarantined）。 */
type Entry = NonNullable<QuarantineListDTO["entries"]>[number];

function EntryRow({ entry, tt, actions }: { entry: Entry; tt: (k: string, p?: Record<string, string | number>) => string; actions?: React.ReactNode }) {
  return (
    <div className={`flex ${toolRowBase} items-center gap-4`}>
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <span className="truncate text-sm font-medium">{agentLabel(entry.agent)} · {entry.project || entry.sessionId}</span>
          <StateBadge state={entry.state} expired={entry.expired} tt={tt} />
        </div>
        <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-text-muted">
          <SizeText bytes={entry.totalBytes} />
          <span>{messageLabel(entry.messageCount, tt)}</span>
          <span>{tt("归档于 {d}", { d: entry.movedAt.slice(0, 10) })}</span>
          <span>{tt("到期 {d}", { d: entry.expiresAt.slice(0, 10) })}</span>
        </div>
        <div className="mt-1 truncate font-mono text-2xs text-text-muted">{(entry.originalPaths ?? []).join(" · ")}</div>
      </div>
      {actions}
    </div>
  );
}

function GroupRow({
  group,
  expanded,
  onToggleExpand,
  onToggleSelect,
  sessions,
  selected,
  onSelect,
  tt,
}: {
  group: QuarantineGroupDTO;
  expanded: boolean;
  onToggleExpand: () => void;
  onToggleSelect: () => void;
  sessions: QuarantineSessionDTO[];
  selected: Set<string>;
  onSelect: (id: string) => void;
  tt: (k: string, p?: Record<string, string | number>) => string;
}) {
  const ids = group.sessionIds ?? [];
  const allSelected = ids.length > 0 && ids.every((id) => selected.has(id));
  return (
    <div>
      <div
        className={`flex ${toolRowBase} cursor-pointer items-center gap-4`}
        onClick={(e) => {
          // 复选框 / 展开按钮各自处理，避免一次点击触发两次 toggle。
          if ((e.target as HTMLElement).closest("input, button")) return;
          onToggleExpand();
        }}
      >
        <Hint content={tt("展开会话")}><button
          className="flex shrink-0 items-center text-text-muted hover:text-text"
          aria-expanded={expanded}
          onClick={onToggleExpand}
        >
          {expanded ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
        </button></Hint>
        <input
          type="checkbox"
          className="shrink-0"
          aria-label={tt("全选该组会话")}
          checked={allSelected}
          onChange={onToggleSelect}
        />
        <div className="min-w-0 flex-1">
          <div className="truncate text-sm font-medium">{agentLabel(group.agent)} · {group.projectPath || tt("未标注项目")}</div>
          <div className="mt-1 flex flex-wrap gap-x-3 text-xs text-text-muted">
            <span>{tt("{n} 个会话", { n: group.sessionCount })}</span>
            <SizeText bytes={group.totalBytes} />
            <span>{tt("{n} 天内 {a} · 7–30 天 {b} · 30 天以上 {c}", { n: 7, a: group.within7d, b: group.d7to30, c: group.over30d })}</span>
          </div>
        </div>
      </div>
      {expanded && (
        <div className="border-l-2 border-border pl-6">
          {sessions.map((s) => (
            <SessionRow key={s.id} session={s} selected={selected.has(s.id)} onSelect={() => onSelect(s.id)} tt={tt} />
          ))}
          {sessions.length === 0 && <div className="px-4 py-3 text-xs text-text-muted">{tt("该组无明细会话")}</div>}
        </div>
      )}
    </div>
  );
}

/** 会话明细：标题优先，回退 id 尾段；副标题显示相对时间 + 消息数。 */
function SessionRow({
  session,
  selected,
  onSelect,
  tt,
}: {
  session: QuarantineSessionDTO;
  selected: boolean;
  onSelect: () => void;
  tt: (k: string, p?: Record<string, string | number>) => string;
}) {
  return (
    <div className={`flex ${toolRowBase} items-center gap-4`}>
      <input type="checkbox" className="shrink-0" checked={selected} onChange={onSelect} aria-label={session.id} />
      <div className="min-w-0 flex-1">
        <div className="truncate text-sm font-medium">{session.title || shortId(session.id)}</div>
        <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-text-muted">
          <span>{messageLabel(session.messageCount, tt)}</span>
          <span>{relativeTime(session.lastActive, tt)}</span>
          <span className="truncate">{session.project || session.agent}</span>
        </div>
        <div className="mt-1 truncate font-mono text-2xs text-text-muted">{(session.paths ?? [])[0] ?? ""}</div>
      </div>
      <span className="shrink-0 text-xs"><SizeText bytes={session.totalBytes} /></span>
    </div>
  );
}

/** 标题缺省时用会话 id 尾段，避免展示完整 UUID 或随机串。 */
function shortId(id: string): string {
  if (id.length <= 12) return id;
  return `…${id.slice(-8)}`;
}

/** 相对时间：优先德式「刚刚 / n 分钟前 / n 小时前 / n 天前」，越界回退日期。 */
function relativeTime(iso: string, tt: (k: string, p?: Record<string, string | number>) => string): string {
  const ms = Date.parse(iso);
  if (!Number.isFinite(ms)) return iso.slice(0, 10);
  const minutes = Math.max(0, Math.floor((Date.now() - ms) / 60_000));
  if (minutes < 1) return tt("刚刚");
  if (minutes < 60) return tt("{n} 分钟前", { n: minutes });
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return tt("{n} 小时前", { n: hours });
  return tt("{n} 天前", { n: Math.floor(hours / 24) });
}
