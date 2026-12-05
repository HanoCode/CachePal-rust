import { useEffect, useMemo, useState } from "react";
import {
  ArrowLeft,
  Bot,
  ChevronRight,
  Gauge,
  RefreshCw,
  Trash2,
  Undo2,
  AlertTriangle,
  FolderOpen,
} from "lucide-react";
import antigravityLogo from "@/assets/agents/antigravity.svg";
import claudeLogo from "@/assets/agents/claude.svg";
import codebuddyLogo from "@/assets/agents/codebuddy.svg";
import codexLogo from "@/assets/agents/codex.svg";
import crushLogo from "@/assets/agents/crush.png";
import cursorLogo from "@/assets/agents/cursor.svg";
import droidLogo from "@/assets/agents/droid.svg";
import geminiLogo from "@/assets/agents/gemini.svg";
import gooseLogo from "@/assets/agents/goose.svg";
import jcodeLogo from "@/assets/agents/jcode.svg";
import minimaxLogo from "@/assets/agents/minimax.svg";
import opencodeLogo from "@/assets/agents/opencode.svg";
import qoderLogo from "@/assets/agents/qoder.svg";
import traeLogo from "@/assets/agents/trae.svg";
import vscodeLogo from "@/assets/agents/vscode.svg";
import windsurfLogo from "@/assets/agents/windsurf.svg";
import workbuddyLogo from "@/assets/agents/workbuddy.svg";
import zcodeLogo from "@/assets/agents/zcode.png";
import type { AiAgentItem, AiAgentScan, AiTrashResult, AiUsageAgent } from "@/services/types";
import { useAiAgentsStore } from "@/stores/aiAgentsStore";
import { trashAiItems, undoAiTrash, openPath, fetchAiUsage } from "@/services/api";
import { useToastStore } from "@/stores/toastStore";
import { SizeText } from "@/components/SizeText";
import { Button } from "@/components/Button";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { Drawer } from "@/components/Drawer";
import { Modal } from "@/components/Modal";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { ToolPageShell, toolRowClass } from "@/components/ToolPageShell";
import { TriStateCheckbox } from "@/components/TriStateCheckbox";
import { ScanState } from "@/components/ScanState";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";
import { Hint } from "@/components/Hint";

/** 金额估算格式化，与「AI 用量」页保持一致。 */
function formatCost(v: number): string {
  if (!Number.isFinite(v) || v <= 0) return "$0.00";
  if (v < 0.01) return `$${v.toFixed(4)}`;
  return `$${v.toFixed(2)}`;
}

/** 风险级别 → 展示映射。颜色沿用 §2 的三色体系，语义与标签对齐 DESIGN.md。 */
const RISK_META: Record<string, { label: string; tone: string; selectable: boolean }> = {
  safe: { label: "可安全清理", tone: "bg-regenerable-soft text-regenerable", selectable: true },
  regret: { label: "看需要", tone: "bg-redownload-soft text-redownload", selectable: true },
  sensitive: { label: "敏感", tone: "bg-redownload-soft text-redownload", selectable: true },
  confirm: { label: "需确认", tone: "bg-destructive-soft text-destructive", selectable: true },
  measure_only: { label: "需二次确认", tone: "bg-destructive-soft text-destructive", selectable: true },
  protected: { label: "不建议删除", tone: "bg-surface-2 text-text-muted", selectable: false },
  unknown: { label: "不建议删除", tone: "bg-surface-2 text-text-muted", selectable: false },
};

function riskMeta(risk: string) {
  return RISK_META[risk] ?? RISK_META.unknown;
}

/** risk 是否可勾选（protected / unknown 锁定，只展示大小）。 */
function isSelectable(risk: string): boolean {
  return riskMeta(risk).selectable;
}

function RiskPill({ risk }: { risk: string }) {
  const meta = riskMeta(risk);
  return (
    <span className={`inline-flex h-[var(--control-h-sm)] shrink-0 items-center rounded-full px-2 text-2xs font-medium whitespace-nowrap ${meta.tone}`}>
      {meta.label}
    </span>
  );
}

/** agent key/icon → 品牌 logo 资产（与后端 Registry 的 Icon 字段对齐）。 */
const AGENT_LOGOS: Record<string, string> = {
  antigravity: antigravityLogo,
  claude: claudeLogo,
  codebuddy: codebuddyLogo,
  codex: codexLogo,
  crush: crushLogo,
  cursor: cursorLogo,
  droid: droidLogo,
  gemini: geminiLogo,
  goose: gooseLogo,
  jcode: jcodeLogo,
  minimax: minimaxLogo,
  opencode: opencodeLogo,
  qoder: qoderLogo,
  trae: traeLogo,
  vscode: vscodeLogo,
  windsurf: windsurfLogo,
  workbuddy: workbuddyLogo,
  zcode: zcodeLogo,
};

/** aiidelist.com 图标的本地镜像，按文件名（去掉扩展名）建立索引。 */
const SITE_LOGOS: Record<string, string> = Object.fromEntries(
  Object.entries(
    import.meta.glob("../assets/agents/site/*", { eager: true, import: "default" }) as Record<string, string>,
  ).map(([path, url]) => [path.split("/").pop()!.replace(/\.[^.]+$/, ""), url]),
);

/** agent 图标：本地品牌 SVG 优先，其次网站图标本地镜像，最后通用机器人兜底。 */
function AgentIcon({ agent, size = 16 }: { agent: AiAgentScan; size?: number }) {
  const key = agent.key?.toLowerCase() ?? "";
  const name = agent.icon?.toLowerCase() ?? "";
  const logo = AGENT_LOGOS[key] ?? AGENT_LOGOS[name] ?? SITE_LOGOS[agent.logo ?? ""];
  if (logo) {
    return (
      <span
        className="flex shrink-0 items-center justify-center overflow-hidden rounded-md bg-surface-2"
        style={{ width: size + 10, height: size + 10 }}
      >
        <img src={logo} alt="" width={size} height={size} className="object-contain" />
      </span>
    );
  }
  // 没有 logo 的 agent 用通用机器人图标兜底，绝不造假图标。
  return (
    <span className="flex shrink-0 items-center justify-center rounded-md bg-surface-2 text-text-muted" style={{ width: size + 10, height: size + 10 }}>
      <Bot size={size} />
    </span>
  );
}

/** agent 卡片（总览页）：外层勾选 = 全选该 agent 的可清项；点击卡片进详情。 */
function AgentCard({
  agent,
  checked,
  indeterminate,
  detailPending,
  onToggle,
  onOpen,
}: {
  agent: AiAgentScan;
  checked: boolean;
  indeterminate: boolean;
  detailPending: boolean;
  onToggle: (on: boolean) => void;
  onOpen: () => void;
}) {
  const tt = useT();
  const selectable = agent.items.filter((i) => isSelectable(i.risk));
  const selectableBytes = selectable.reduce((a, i) => a + i.sizeBytes, 0);
  return (
    // 紧凑单行布局：大 logo 作视觉锚点，名称与体积左右对齐，详情箭头贴右缘。
    <div className="relative flex min-h-[84px] items-center gap-3 rounded-xl border border-border bg-surface px-3 py-2.5 transition-colors hover:bg-surface-2/40">
      <div className="flex w-4 shrink-0 justify-center">
        <TriStateCheckbox
          checked={checked}
          indeterminate={indeterminate}
          disabled={detailPending || selectable.length === 0}
          onChange={() => onToggle(!(checked && !indeterminate))}
          label={tt("全选 {name} 的可清理项", { name: agent.name })}
        />
      </div>
      <button
        type="button"
        onClick={onOpen}
        className="focus-ring interactive flex min-w-0 flex-1 items-center gap-3 rounded-lg text-left"
      >
        <AgentIcon agent={agent} size={34} />
        <span className="min-w-0 flex-1">
          <span className="flex items-baseline justify-between gap-2">
            <span className="truncate text-sm font-medium">{agent.name}</span>
            <span className="tabular shrink-0 text-sm font-semibold">{formatBytes(agent.totalBytes)}</span>
          </span>
          <span className="mt-1 flex items-baseline justify-between gap-2">
            <span className="truncate text-2xs text-text-muted">{agent.homePath}</span>
            <span className="shrink-0 text-2xs text-text-muted">
              {detailPending
                ? tt("正在扫描缓存明细…")
                : tt("{n} 类可清理 · 可回收 {size}", { n: selectable.length, size: formatBytes(selectableBytes) })}
            </span>
          </span>
        </span>
        <ChevronRight size={14} aria-hidden="true" className="shrink-0 text-text-muted" />
      </button>
    </div>
  );
}

/** agent 详情页的条目行。 */
function ItemRow({
  item,
  checked,
  onToggle,
  onOpenDetail,
}: {
  item: AiAgentItem;
  checked: boolean;
  onToggle: (v: boolean) => void;
  onOpenDetail: () => void;
}) {
  const tt = useT();
  const selectable = isSelectable(item.risk);
  return (
    <div className={toolRowClass}>
      <div className="flex w-6 shrink-0 justify-center">
        <input
          type="checkbox"
          checked={checked}
          disabled={!selectable}
          onChange={(e) => onToggle(e.target.checked)}
          aria-label={tt("选择 {name}", { name: item.name })}
          className="focus-ring h-4 w-4 cursor-pointer accent-accent disabled:cursor-not-allowed disabled:opacity-40"
        />
      </div>
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <Hint content={tt("查看详情")}><button
            type="button"
            onClick={onOpenDetail}
            className="focus-ring interactive truncate text-sm font-medium hover:text-accent"
          >
            {item.name}
          </button></Hint>
          <RiskPill risk={item.risk} />
        </div>
        <div className="mt-0.5 truncate text-xs text-text-secondary">
          {item.desc}
        </div>
        <div className="mt-1 truncate font-mono text-2xs text-text-muted">
          {item.paths.length > 1 ? tt("{n} 个位置", { n: item.paths.length }) : item.path}
        </div>
      </div>
      <SizeText bytes={item.sizeBytes} className="shrink-0" />
      <Hint content={tt("打开目录")}><button
        type="button"
        onClick={() => void openPath(item.path)}
        className="focus-ring interactive shrink-0 rounded-lg p-2 text-text-muted hover:bg-surface-2 hover:text-text"
        aria-label={tt("打开目录")}
      >
        <FolderOpen size={14} />
      </button></Hint>
    </div>
  );
}

/** 条目详情抽屉：只读元信息 + 逐路径打开。 */
function ItemDetailDrawer({ item, onClose }: { item: AiAgentItem | null; onClose: () => void }) {
  const tt = useT();
  return (
    <Drawer open={!!item} onClose={onClose} title={item ? item.name : tt("详情")}>
      {item && (
        <div>
          <div className="flex items-center gap-2">
            <RiskPill risk={item.risk} />
            <SizeText bytes={item.sizeBytes} />
          </div>
          {item.desc && (
            <p className="mt-3 rounded-lg bg-surface-2 p-3 text-xs leading-normal text-text-secondary">
              {item.desc}
            </p>
          )}
          <dl className="mt-4 grid grid-cols-[76px_minmax(0,1fr)] gap-x-3 gap-y-2 text-xs">
            <div className="contents">
              <dt className="text-text-muted">{tt("文件数")}</dt>
              <dd className="text-text">{item.fileCount}</dd>
            </div>
            <div className="contents">
              <dt className="text-text-muted">{tt("位置")}</dt>
              <dd className="text-text">{tt("{n} 个", { n: item.paths.length })}</dd>
            </div>
          </dl>
          <div className="mt-3 space-y-1.5">
            {item.paths.map((p) => (
              <div key={p} className="flex items-center justify-between gap-2 rounded-lg bg-surface-2/60 px-3 py-2">
                <span className="min-w-0 break-all font-mono text-2xs text-text-secondary">{p}</span>
                <button
                  type="button"
                  onClick={() => void openPath(p)}
                  className="focus-ring interactive shrink-0 rounded-lg px-2 py-1 text-2xs text-text-muted hover:bg-surface-2 hover:text-text"
                >
                  {tt("打开目录")}
                </button>
              </div>
            ))}
          </div>
        </div>
      )}
    </Drawer>
  );
}

function AiToolsScanState({
  tt,
}: {
  tt: (k: string, p?: Record<string, string | number>) => string;
}) {
  return (
    <ScanState
      tone="compact"
      title={tt("正在扫描 AI 工具目录")}
      description={tt("正在检查本机已安装的工具、配置目录与缓存位置")}
      className="mx-auto max-w-2xl"
    />
  );
}

/** agent 详情页顶部的用量卡片：只读展示该 agent 近 30 天的本地 token 用量。 */
function AgentUsageCard({
  usage,
  loading,
  onOpenUsage,
}: {
  usage: AiUsageAgent | null;
  loading: boolean;
  onOpenUsage?: () => void;
}) {
  const tt = useT();
  if (loading) {
    return (
      <div className="mb-4 rounded-xl border border-border bg-surface px-4 py-3 text-xs text-text-muted">
        {tt("正在读取本地会话用量…")}
      </div>
    );
  }
  if (!usage || usage.totalTokens === 0) {
    return (
      <div className="mb-4 rounded-xl border border-border bg-surface px-4 py-3 text-xs text-text-muted">
        {tt("近 30 天没有可读的 token 用量")}
      </div>
    );
  }
  return (
    <div className="mb-4 rounded-xl border border-border bg-surface p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="flex items-center gap-2 text-xs font-medium text-text-secondary">
          <Gauge size={14} className="text-accent" />
          {tt("AI 用量")} · {tt("近 30 天")}
        </span>
        {onOpenUsage && (
          <button
            type="button"
            onClick={onOpenUsage}
            className="focus-ring interactive rounded-md px-1 text-2xs text-accent hover:underline"
          >
            {tt("查看用量详情")} <ChevronRight size={11} className="inline" />
          </button>
        )}
      </div>
      <div className="mt-2 flex flex-wrap items-baseline justify-between gap-3">
        <div>
          <div className="text-2xs text-text-muted">{tt("估算花费（本地可见部分）")}</div>
          <div className="mt-0.5 text-xl font-semibold tabular">{formatCost(usage.estimatedCost)}</div>
        </div>
        <div className="text-right">
          <div className="text-2xs text-text-muted">{tt("总 token")}</div>
          <div className="mt-0.5 text-base font-medium tabular">{usage.totalTokens.toLocaleString()}</div>
        </div>
      </div>
      <div className="mt-2 grid grid-cols-2 gap-x-4 gap-y-1 text-3xs text-text-muted sm:grid-cols-4">
        <span>{tt("输入")} <span className="tabular text-text-secondary">{usage.input.toLocaleString()}</span></span>
        <span>{tt("输出")} <span className="tabular text-text-secondary">{usage.output.toLocaleString()}</span></span>
        <span>{tt("缓存读")} <span className="tabular text-text-secondary">{usage.cacheRead.toLocaleString()}</span></span>
        <span>{tt("缓存写")} <span className="tabular text-text-secondary">{usage.cacheWrite.toLocaleString()}</span></span>
      </div>
      {usage.models.length > 0 && (
        <div className="mt-3 border-t border-border/70 pt-2">
          <div className="mb-1 text-2xs text-text-muted">{tt("按模型")}</div>
          {usage.models.map((m) => (
            <div key={m.model} className="flex items-center justify-between gap-3 py-1 text-2xs">
              <span className="min-w-0 truncate text-text-secondary">{m.model}</span>
              <span className="shrink-0 tabular">{m.totalTokens.toLocaleString()} tok</span>
              <span className="w-16 shrink-0 text-right tabular">{m.priced ? formatCost(m.cost) : "—"}</span>
            </div>
          ))}
        </div>
      )}
      {usage.unpricedTokens > 0 && (
        <p className="mt-2 text-2xs text-text-muted">
          {tt("有 {n} 个 token 未计入金额：没有配置单价的模型。", { n: usage.unpricedTokens.toLocaleString() })}
        </p>
      )}
    </div>
  );
}

/**
 * AI 工具页：总览（agent 卡片 + 外层勾选）→ 点击卡片进详情（面包屑返回，
 * 内层条目部分/全选）。清理统一走回收站；勾选中含危险项（非 safe）时
 * 弹确认弹窗列出后果。
 */
export function AiHubView({
  onNavigate,
}: {
  onNavigate?: (view: string, agentKey?: string, agentName?: string) => void;
}) {
  const tt = useT();
  const { list, loading, detailsLoading, error, detailError, load } = useAiAgentsStore();
  const showToast = useToastStore((s) => s.show);

  const [activeKey, setActiveKey] = useState<string | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [cleaning, setCleaning] = useState(false);
  const [lastResult, setLastResult] = useState<AiTrashResult | null>(null);
  const [undoing, setUndoing] = useState(false);
  const [detailItem, setDetailItem] = useState<AiAgentItem | null>(null);
  const [agentUsage, setAgentUsage] = useState<AiUsageAgent | null>(null);
  const [usageLoading, setUsageLoading] = useState(false);

  useEffect(() => {
    void load();
  }, [load]);

  const agents = useMemo(() => list?.agents ?? [], [list]);
  const installed = useMemo(() => agents.filter((a) => a.installed), [agents]);
  const active = agents.find((a) => a.key === activeKey) ?? null;

  /** 详情页用量：复用全局扫描结果按 agent key 取分项，异步加载不阻塞清理列表。 */
  useEffect(() => {
    const key = active?.key;
    if (!key) {
      setAgentUsage(null);
      return;
    }
    let cancelled = false;
    setAgentUsage(null);
    setUsageLoading(true);
    void fetchAiUsage(30)
      .then((u) => { if (!cancelled) setAgentUsage(u.agents.find((a) => a.key === key) ?? null); })
      .catch(() => { if (!cancelled) setAgentUsage(null); })
      .finally(() => { if (!cancelled) setUsageLoading(false); });
    return () => { cancelled = true; };
  }, [active?.key]);

  /** 全部已扫描条目（跨 agent），勾选与危险判定都在这上面做。 */
  const allItems = useMemo(() => agents.flatMap((a) => a.items), [agents]);
  const itemByPath = useMemo(() => {
    const m = new Map<string, AiAgentItem>();
    for (const it of allItems) for (const p of it.paths) if (!m.has(p)) m.set(p, it);
    return m;
  }, [allItems]);

  const selectedItems = useMemo(() => {
    const seen = new Set<string>();
    const out: AiAgentItem[] = [];
    for (const p of selected) {
      const it = itemByPath.get(p);
      if (it && !seen.has(it.agentKey + "/" + it.targetID)) {
        seen.add(it.agentKey + "/" + it.targetID);
        out.push(it);
      }
    }
    return out;
  }, [selected, itemByPath]);
  const selectedBytes = selectedItems.reduce((a, i) => a + i.sizeBytes, 0);
  const dangerous = useMemo(() => selectedItems.filter((i) => i.risk !== "safe"), [selectedItems]);

  /** agent 级勾选状态：全选 / 半选 / 未选（只统计可勾选条目）。 */
  const agentSelState = (a: AiAgentScan) => {
    const sel = a.items.filter((i) => isSelectable(i.risk));
    const picked = sel.filter((i) => selected.has(i.paths[0])).length;
    return { count: sel.length, picked, all: sel.length > 0 && picked === sel.length, some: picked > 0 };
  };

  const toggleAgent = (a: AiAgentScan, on: boolean) => {
    setSelected((prev) => {
      const next = new Set(prev);
      for (const i of a.items) {
        if (!isSelectable(i.risk)) continue;
        if (on) for (const p of i.paths) next.add(p);
        else for (const p of i.paths) next.delete(p);
      }
      return next;
    });
  };

  const toggleItem = (item: AiAgentItem, v: boolean) => {
    setSelected((prev) => {
      const next = new Set(prev);
      for (const p of item.paths) {
        if (v) next.add(p);
        else next.delete(p);
      }
      return next;
    });
  };

  const runTrash = async () => {
    setCleaning(true);
    try {
      const result = await trashAiItems([...selected]);
      setLastResult(result);
      setConfirmOpen(false);
      setSelected(new Set());
      if (result.deletedCount > 0) {
        showToast(tt("已清理 {n} 项，回收 {size}，可从回收站还原", { n: result.deletedCount, size: formatBytes(result.reclaimed) }));
      } else if (result.failedCount > 0) {
        showToast(tt("清理失败，见逐项原因"), "error");
      } else {
        showToast(tt("没有项被清理"), "info");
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
      const ok = await undoAiTrash(lastResult.taskID);
      showToast(ok ? tt("已从回收站还原") : tt("还原失败：回收站可能已被清空"), ok ? "success" : "error");
      if (ok) {
        setLastResult(null);
        await load();
      }
    } finally {
      setUndoing(false);
    }
  };

  /** 点「清理」：含危险项时先弹确认弹窗；纯 safe 项直接执行。 */
  const requestClean = () => {
    if (dangerous.length > 0) setConfirmOpen(true);
    else void runTrash();
  };

  const goBack = () => {
    setActiveKey(null);
  };

  if (error) {
    return (
      <div className="flex flex-1 items-center justify-center">
        <div className="card max-w-md p-6 text-center text-sm text-destructive">{error}</div>
      </div>
    );
  }

  const undoButton = lastResult?.undoable ? (
    <Button variant="ghost" icon={Undo2} size="sm" spinning={undoing} disabled={undoing} onClick={() => void runUndo()}>
      {undoing ? tt("撤销中…") : tt("撤销上次清理")}
    </Button>
  ) : null;

  const rescanButton = (
    <Button variant="primary" icon={RefreshCw} size="sm" disabled={loading || detailsLoading} onClick={() => void load()}>
      {loading || detailsLoading ? tt("扫描中…") : tt("重新扫描")}
    </Button>
  );

  const footer = (
    <>
      <div className="text-xs text-text-muted">
        {tt("已选中")} <strong className="tabular text-text">{selectedItems.length}</strong> {tt("项")}
        {selectedBytes > 0 && ` · ${formatBytes(selectedBytes)}`}
        {dangerous.length > 0 && (
          <span className="ml-2 text-redownload">{tt("含 {n} 项需确认", { n: dangerous.length })}</span>
        )}
      </div>
      <div className="flex items-center gap-2">
        {undoButton}
        <Button variant="danger" icon={Trash2} disabled={selectedItems.length === 0 || cleaning} onClick={requestClean}>
          {tt("移到回收站")}
        </Button>
      </div>
    </>
  );

  /* ── 详情页：单个 agent 的扫描结果 ─────────────────────────────────────── */
  if (active) {
    const sel = agentSelState(active);
    return <>
      <ToolPageShell
        title={active.name}
        subtitle={
          <Hint content={tt("返回 AI 工具")}><button
            type="button"
            onClick={goBack}
            className="focus-ring interactive inline-flex items-center gap-1.5 rounded-lg text-xs text-text-secondary hover:text-accent"
          >
            <ArrowLeft size={13} className="shrink-0" />
            <span className="hover:underline">{tt("AI 工具")}</span>
            <ChevronRight size={12} className="text-text-muted" />
            <span className="font-medium text-text">{active.name}</span>
            <AgentIcon agent={active} size={12} />
          </button></Hint>
        }
        actions={<>
          {undoButton}
          {active.items.length > 0 && rescanButton}
        </>}
        toolbar={<div className="flex w-full items-center justify-between gap-3">
          <label className="flex w-fit cursor-pointer items-center gap-2 text-xs text-text-secondary">
            <TriStateCheckbox
              checked={sel.all}
              indeterminate={sel.some && !sel.all}
              disabled={sel.count === 0}
              onChange={() => toggleAgent(active, !(sel.all && !sel.some))}
              label={tt("全选 {name} 的可清理项", { name: active.name })}
            />
            {tt("全选")}
            <span className="tabular text-2xs text-text-muted">({sel.picked}/{sel.count})</span>
          </label>
          <span className="truncate text-2xs text-text-muted">
            {active.homePath} · {tt("共 {size}", { size: formatBytes(active.totalBytes) })}
          </span>
        </div>}
        footer={footer}
      >
        <AgentUsageCard
          usage={agentUsage}
          loading={usageLoading}
          onOpenUsage={
            onNavigate && active
              ? () => onNavigate("aiusage", active.key, active.name)
              : undefined
          }
        />
        {active.items.length === 0 ? (
          <ToolEmptyState
            title={tt("没有可清理的项目")}
            description={tt("重新扫描或调整筛选条件后查看结果。")}
            action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("重新扫描")}</Button>}
          />
        ) : (
          active.items.map((it) => (
            <ItemRow
              key={it.targetID}
              item={it}
              checked={it.paths.every((p) => selected.has(p))}
              onToggle={(v) => toggleItem(it, v)}
              onOpenDetail={() => setDetailItem(it)}
            />
          ))
        )}
      </ToolPageShell>

      <ItemDetailDrawer item={detailItem} onClose={() => setDetailItem(null)} />

      <DangerConfirmModal
        open={confirmOpen}
        dangerous={dangerous}
        totalBytes={selectedBytes}
        cleaning={cleaning}
        onClose={() => setConfirmOpen(false)}
        onConfirm={() => void runTrash()}
      />
    </>;
  }

  /* ── 总览页：agent 卡片 ─────────────────────────────────────────────────── */
  return <>
    <ToolPageShell
      title={tt("AI 工具")}
      subtitle={loading
        ? tt("正在扫描 AI 工具目录…")
        : detailsLoading
          ? tt("已检测到 {n} 个工具，正在扫描缓存明细…", { n: installed.length })
          : tt("{n} 个已安装 · 共占用 {size}", { n: installed.length, size: formatBytes(agents.reduce((a, x) => a + x.totalBytes, 0)) })}
      actions={<>{undoButton}{(loading || detailsLoading || installed.length > 0) && rescanButton}</>}
      divided={false}
      footer={footer}
    >
      <div className="p-4">
        {loading ? (
          <AiToolsScanState tt={tt} />
        ) : installed.length === 0 ? (
          <ToolEmptyState
            title={tt("没有检测到 AI 工具")}
            description={tt("支持 Claude Code、Codex、Cursor、TRAE、WorkBuddy、Qoder 等；安装后这里会自动出现。")}
            action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("重新扫描")}</Button>}
          />
        ) : (
          <>
            {detailError && <div className="mb-3 text-xs text-destructive">{tt("缓存明细扫描失败：{error}", { error: detailError })}</div>}
            {!detailsLoading && <div className="mb-3">
              <AIAnalysisCard
                mode="items"
                domain="ai-assets"
                items={allItems.slice(0, 80).map((it) => ({
                  id: it.targetID,
                  name: it.name,
                  category: it.agentKey || "model",
                  sizeBytes: it.sizeBytes,
                  itemCount: it.fileCount,
                  risk: it.risk,
                  selectable: false,
                }))}
                compact
                onAdvice={(advice) => {
                  if (advice.action === "show_details" || advice.action === "navigate_to") {
                    const item = allItems.find((x) => x.targetID === advice.target);
                    if (item) setDetailItem(item);
                  } else if (advice.action === "run_scan") {
                    void load();
                  }
                }}
              />
            </div>}
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
              {installed.map((a) => {
                const st = agentSelState(a);
                return (
                  <AgentCard
                    key={a.key}
                    agent={a}
                    checked={st.all}
                    indeterminate={st.some && !st.all}
                    detailPending={detailsLoading}
                    onToggle={(on) => toggleAgent(a, on)}
                    onOpen={() => setActiveKey(a.key)}
                  />
                );
              })}
            </div>
          </>
        )}
      </div>
    </ToolPageShell>

    <DangerConfirmModal
      open={confirmOpen}
      dangerous={dangerous}
      totalBytes={selectedBytes}
      cleaning={cleaning}
      onClose={() => setConfirmOpen(false)}
      onConfirm={() => void runTrash()}
    />
  </>;
}

/** 危险项确认弹窗：勾选集中含非 safe 项时列出后果，要求显式确认。 */
function DangerConfirmModal({
  open,
  dangerous,
  totalBytes,
  cleaning,
  onClose,
  onConfirm,
}: {
  open: boolean;
  dangerous: AiAgentItem[];
  totalBytes: number;
  cleaning: boolean;
  onClose: () => void;
  onConfirm: () => void;
}) {
  const tt = useT();
  return (
    <Modal open={open} onClose={onClose} label={tt("确认清理")} width={560}>
      <div className="flex flex-col gap-4">
        <div className="flex items-center gap-2">
          <AlertTriangle size={18} className="text-redownload" />
          <h2 className="text-lg font-semibold">{tt("勾选中包含 {n} 项有风险的内容", { n: dangerous.length })}</h2>
        </div>
        <p className="text-xs leading-normal text-text-secondary">
          {tt("以下内容不是纯缓存，删除后可能无法恢复或需要重新下载/登录。请逐项确认：")}
        </p>
        <div className="max-h-64 overflow-auto rounded-xl border border-border">
          {dangerous.map((it) => (
            <div key={it.agentKey + "/" + it.targetID} className="flex items-center gap-3 border-b border-border px-3 py-2.5 last:border-b-0">
              <RiskPill risk={it.risk} />
              <div className="min-w-0 flex-1">
                <div className="truncate text-sm">{it.name}</div>
                <div className="truncate text-2xs text-text-muted">{it.desc}</div>
              </div>
              <SizeText bytes={it.sizeBytes} className="shrink-0" />
            </div>
          ))}
        </div>
        <div className="flex items-center justify-between gap-3">
          <span className="text-2xs text-text-muted">
            {tt("全部进系统回收站，可撤销 · 共 {size}", { size: formatBytes(totalBytes) })}
          </span>
          <div className="flex items-center gap-2">
            <Button variant="ghost" onClick={onClose}>{tt("取消")}</Button>
            <Button variant="danger" icon={Trash2} disabled={cleaning} onClick={onConfirm}>
              {cleaning ? tt("清理中…") : tt("仍然清理")}
            </Button>
          </div>
        </div>
      </div>
    </Modal>
  );
}
