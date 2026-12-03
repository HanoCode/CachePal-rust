import { useEffect, useMemo, useState } from "react";
import { Bot, Boxes, RefreshCw, Settings2 } from "lucide-react";
import { ToolPageShell, toolTabClass } from "@/components/ToolPageShell";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { Button } from "@/components/Button";
import { ModelPriceModal } from "@/components/ModelPriceModal";
import { SizeText } from "@/components/SizeText";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { showToast } from "@/stores/toastStore";
import { fetchAiAssets, fetchAiUsage } from "@/services/api";
import type { AiAssets, AiUsage, AiUsageAgent } from "@/services/types";
import { Hint } from "@/components/Hint";

type Tab = "usage" | "assets";

const RUNTIME_NAMES: Record<string, string> = {
  ollama: "Ollama",
  lmstudio: "LM Studio",
  huggingface: "Hugging Face",
  llamacpp: "llama.cpp",
  omlx: "oMLX",
};

function formatCost(v: number): string {
  if (!Number.isFinite(v) || v <= 0) return "$0.00";
  if (v < 0.01) return `$${v.toFixed(4)}`;
  return `$${v.toFixed(2)}`;
}

/** 用量与花费：本地会话转录里的 token × 模型设置里的单价。只读展示。 */
export function AiUsageView({
  agentKey,
  agentName,
  onBack,
}: {
  /** 从 AI 工具详情页进入时，只展示该 agent 的用量。 */
  agentKey?: string;
  agentName?: string;
  onBack?: () => void;
}) {
  const tt = useT();
  const settings = useSettingsStore((s) => s.settings);
  const updateSettings = useSettingsStore((s) => s.update);
  const loadSettings = useSettingsStore((s) => s.load);
  const settingsLoaded = useSettingsStore((s) => s.loaded);

  const [tab, setTab] = useState<Tab>("usage");
  const [period, setPeriod] = useState(30);
  const [usage, setUsage] = useState<AiUsage | null>(null);
  const [assets, setAssets] = useState<AiAssets | null>(null);
  const [loading, setLoading] = useState(false);
  const [priceOpen, setPriceOpen] = useState(false);

  const loadUsage = async (days = period) => {
    setLoading(true);
    try {
      setUsage(await fetchAiUsage(days));
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setLoading(false);
    }
  };

  const loadAssets = async () => {
    setLoading(true);
    try {
      setAssets(await fetchAiAssets());
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!settingsLoaded) void loadSettings();
  }, [settingsLoaded, loadSettings]);

  useEffect(() => {
    if (tab === "usage") void loadUsage(period);
    if (tab === "assets" && assets === null && !loading) void loadAssets();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab, period]);

  const scopedAgent = agentKey ? usage?.agents.find((a) => a.key === agentKey) : null;
  const agentNotFound = Boolean(agentKey && usage && !scopedAgent);

  /** 从 AI 工具进入时按 agent key 收窄统计；无 key 时保留全局汇总。 */
  const scopedUsage = useMemo(() => {
    if (!usage || agentNotFound) return null;
    if (!scopedAgent) return usage;
    return {
      ...usage,
      input: scopedAgent.input,
      output: scopedAgent.output,
      cacheRead: scopedAgent.cacheRead,
      cacheWrite: scopedAgent.cacheWrite,
      totalTokens: scopedAgent.totalTokens,
      estimatedCost: scopedAgent.estimatedCost,
      unpricedTokens: scopedAgent.unpricedTokens,
      observedModels: scopedAgent.models.map((m) => m.model),
      agents: [scopedAgent],
      models: scopedAgent.models,
    };
  }, [usage, scopedAgent, agentNotFound]);

  const unpricedTotal = useMemo(() => scopedUsage?.unpricedTokens ?? 0, [scopedUsage]);

  const savePrices = (next: import("@/services/types").ModelPrice[]) => {
    updateSettings("modelPrices", next);
    showToast(tt("模型价格已保存"), "success");
    // 价格变了，重新计算当前页金额。
    if (tab === "usage") void loadUsage();
  };

  const toolbar = (
    <>
      <button type="button" onClick={() => setTab("usage")} className={toolTabClass(tab === "usage")}>
        <Bot size={14} className="mr-1.5 inline" />
        {tt("用量与花费")}
      </button>
      {!agentKey && (
        <button type="button" onClick={() => setTab("assets")} className={toolTabClass(tab === "assets")}>
          <Boxes size={14} className="mr-1.5 inline" />
          {tt("已安装软件与模型")}
        </button>
      )}
      {tab === "usage" && (
        <div className="ml-auto flex items-center gap-0.5">
          {[
            { days: 7, label: tt("近 7 天") },
            { days: 30, label: tt("近 30 天") },
            { days: 0, label: tt("全部") },
          ].map((p) => (
            <button
              key={p.days}
              type="button"
              onClick={() => setPeriod(p.days)}
              className={toolTabClass(period === p.days)}
            >
              {p.label}
            </button>
          ))}
        </div>
      )}
    </>
  );

  const refreshButton = (
    <Button
      variant="ghost"
      icon={RefreshCw}
      size="sm"
      disabled={loading}
      onClick={() => void (tab === "usage" ? loadUsage() : loadAssets())}
    >
      {loading ? tt("扫描中…") : tt("重新扫描")}
    </Button>
  );

  return (
    <>
      <ToolPageShell
        title={tt("AI 用量")}
        subtitle={
          agentKey && agentName && onBack ? (
            <BreadcrumbBack
              parent={tt("AI 工具")}
              current={`${agentName} · ${tt("AI 用量")}`}
              onBack={onBack}
            />
          ) : (
            tt("本地 token 用量与估算花费；只读，不参与清理决策")
          )
        }
        actions={
          <>
            {tab === "usage" && (
              <Button variant="ghost" icon={Settings2} size="sm" onClick={() => setPriceOpen(true)}>
                {tt("模型价格")}
              </Button>
            )}
            {refreshButton}
          </>
        }
        toolbar={toolbar}
        divided={false}
      >
        {tab === "usage" ? (
          agentNotFound ? (
            <ToolEmptyState
              kind="tool"
              title={tt("该工具没有可读的 token 用量")}
              description={tt("没有在本地会话转录里找到 usage 字段。订阅制工具或云端调用不在此列。")}
            />
          ) : (
            <UsagePane
              usage={scopedUsage}
              loading={loading}
              unpricedTotal={unpricedTotal}
              scoped={Boolean(agentKey)}
              onOpenPrices={() => setPriceOpen(true)}
            />
          )
        ) : (
          <AssetsPane assets={assets} loading={loading} />
        )}
      </ToolPageShell>

      <ModelPriceModal
        open={priceOpen}
        onClose={() => setPriceOpen(false)}
        prices={settings.modelPrices ?? []}
        observedModels={scopedUsage?.observedModels ?? []}
        onSave={savePrices}
      />
    </>
  );
}

function UsagePane({
  usage,
  loading,
  unpricedTotal,
  scoped,
  onOpenPrices,
}: {
  usage: AiUsage | null;
  loading: boolean;
  unpricedTotal: number;
  /** 单 agent 视图：隐藏按工具分组与全局预算条。 */
  scoped: boolean;
  onOpenPrices: () => void;
}) {
  const tt = useT();
  if (!usage) {
    return (
      <ToolEmptyState
        kind="tool"
        title={loading ? tt("正在读取本地会话用量…") : tt("还没有用量数据")}
        description={tt("用量来自本机会话转录；首次读取需要逐行解析，可能稍慢。")}
      />
    );
  }
  if (usage.totalTokens === 0) {
    return (
      <ToolEmptyState
        kind="tool"
        title={tt("本机没有可读的 token 用量")}
        description={tt("没有在本地会话转录里找到 usage 字段。订阅制工具或云端调用不在此列。")}
      />
    );
  }
  return (
    <div className="flex flex-col gap-4 p-5">
      <div className="rounded-xl border border-border bg-surface p-4">
        <div className="flex flex-wrap items-baseline justify-between gap-3">
          <div>
            <div className="text-xs text-text-muted">{tt("估算花费（本地可见部分）")}</div>
            <div className="mt-1 text-2xl font-semibold tabular">{formatCost(usage.estimatedCost)}</div>
          </div>
          <div className="text-right">
            <div className="text-xs text-text-muted">{tt("总 token")}</div>
            <div className="mt-1 text-lg font-medium tabular">{usage.totalTokens.toLocaleString()}</div>
          </div>
        </div>
        <div className="mt-3 grid grid-cols-2 gap-x-4 gap-y-1 text-3xs text-text-muted sm:grid-cols-4">
          <span>{tt("输入")} <span className="tabular text-text-secondary">{usage.input.toLocaleString()}</span></span>
          <span>{tt("输出")} <span className="tabular text-text-secondary">{usage.output.toLocaleString()}</span></span>
          <span>{tt("缓存读")} <span className="tabular text-text-secondary">{usage.cacheRead.toLocaleString()}</span></span>
          <span>{tt("缓存写")} <span className="tabular text-text-secondary">{usage.cacheWrite.toLocaleString()}</span></span>
        </div>
        {!scoped && usage.budgetUSD > 0 && usage.periodDays === 30 && (
          <div className="mt-3">
            <div className="flex items-baseline justify-between text-2xs text-text-muted">
              <span>{tt("30 天预算")} {formatCost(usage.budgetUSD)}</span>
              <span className={usage.estimatedCost > usage.budgetUSD ? "tabular text-destructive" : "tabular"}>
                {Math.min(999, Math.round((usage.estimatedCost / usage.budgetUSD) * 100))}%
              </span>
            </div>
            <div className="mt-1 h-1.5 overflow-hidden rounded-full bg-surface-2">
              <div
                className={`h-full rounded-full ${usage.estimatedCost > usage.budgetUSD ? "bg-destructive" : "bg-accent"}`}
                style={{ width: `${Math.min(100, (usage.estimatedCost / usage.budgetUSD) * 100)}%` }}
              />
            </div>
          </div>
        )}
        {unpricedTotal > 0 && (
          <div className="mt-3 flex flex-wrap items-center gap-2 rounded-lg bg-surface-2/60 px-3 py-2 text-xs text-text-secondary">
            <span>
              {tt("有 {n} 个 token 未计入金额：没有配置单价的模型。", { n: unpricedTotal.toLocaleString() })}
            </span>
            <button type="button" onClick={onOpenPrices} className="focus-ring interactive rounded-md px-1.5 py-0.5 text-xs font-medium text-accent hover:underline">
              {tt("去设置单价")}
            </button>
          </div>
        )}
        <p className="mt-3 text-2xs leading-relaxed text-text-muted">{usage.note}</p>
      </div>

      {!scoped && (
        <div className="overflow-hidden rounded-xl border border-border bg-surface">
          <div className="border-b border-border px-4 py-2.5 text-xs font-medium text-text-secondary">{tt("按 AI 工具")}</div>
          <div className="divide-y divide-border/70">
            {usage.agents.map((a) => (
              <AgentUsageRow key={a.key} agent={a} />
            ))}
          </div>
        </div>
      )}

      <div className="overflow-hidden rounded-xl border border-border bg-surface">
        <div className="border-b border-border px-4 py-2.5 text-xs font-medium text-text-secondary">{tt("按模型")}</div>
        <div className="divide-y divide-border/70">
          {usage.models.map((m) => (
            <div key={m.model} className="flex items-center justify-between gap-3 px-4 py-2.5">
              <span className="min-w-0 truncate text-xs">
                {m.model}
                {!m.priced && <span className="ml-1.5 rounded bg-surface-2 px-1.5 py-0.5 text-3xs text-text-muted">{tt("未配置单价")}</span>}
              </span>
              <span className="shrink-0 text-xs tabular text-text-secondary">{m.totalTokens.toLocaleString()} tok</span>
              <span className="w-20 shrink-0 text-right text-xs tabular text-text">{m.priced ? formatCost(m.cost) : "—"}</span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function AgentUsageRow({ agent }: { agent: AiUsageAgent }) {
  const tt = useT();
  const [open, setOpen] = useState(false);
  return (
    <div>
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full items-center justify-between gap-3 px-4 py-3 text-left hover:bg-surface-2/35"
      >
        <span className="flex min-w-0 items-center gap-2">
          <span className="truncate text-sm font-medium">{agent.name}</span>
          {agent.unpricedTokens > 0 && (
            <span className="shrink-0 rounded bg-surface-2 px-1.5 py-0.5 text-3xs text-text-muted">
              {tt("含未计价 token")}
            </span>
          )}
        </span>
        <span className="shrink-0 text-xs tabular text-text-secondary">{agent.totalTokens.toLocaleString()} tok</span>
        <span className="w-20 shrink-0 text-right text-sm font-medium tabular">{formatCost(agent.estimatedCost)}</span>
      </button>
      {open && (
        <div className="bg-surface-2/25 px-4 pb-2">
          {agent.models.map((m) => (
            <div key={m.model} className="flex items-center justify-between gap-3 py-1.5 pl-4 text-2xs text-text-secondary">
              <span className="min-w-0 truncate">{m.model}</span>
              <span className="shrink-0 tabular">{m.totalTokens.toLocaleString()} tok</span>
              <span className="w-20 shrink-0 text-right tabular">{m.priced ? formatCost(m.cost) : "—"}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

function AssetsPane({ assets, loading }: { assets: AiAssets | null; loading: boolean }) {
  const tt = useT();
  if (!assets) {
    return (
      <ToolEmptyState
        kind="tool"
        title={loading ? tt("正在盘点已安装的 AI 软件与模型…") : tt("还没有盘点数据")}
        description={tt("软件按 AI 工具注册表检测；模型按本地常见目录布局统计。只读，不提供删除。")}
      />
    );
  }
  return (
    <div className="flex flex-col gap-4 p-5">
      <p className="text-2xs leading-relaxed text-text-muted">{assets.note}</p>

      <div className="overflow-hidden rounded-xl border border-border bg-surface">
        <div className="flex items-baseline justify-between border-b border-border px-4 py-2.5">
          <span className="text-xs font-medium text-text-secondary">{tt("已安装 AI 软件")}</span>
          <span className="text-2xs text-text-muted">{assets.tools.length}</span>
        </div>
        <div className="divide-y divide-border/70">
          {assets.tools.length === 0 && <div className="px-4 py-6 text-center text-xs text-text-muted">{tt("未检测到 AI 软件")}</div>}
          {assets.tools.map((t) => (
            <div key={t.key} className="flex items-center justify-between gap-3 px-4 py-3">
              <span className="min-w-0">
                <span className="block truncate text-sm font-medium">{t.name}</span>
                <span className="block truncate text-2xs text-text-muted">{t.homePath || t.desc}</span>
              </span>
              <span className="shrink-0 text-2xs text-text-muted">{tt("{n} 类可清理", { n: t.targetCount })}</span>
              <span className="w-20 shrink-0 text-right text-sm tabular">
                <SizeText bytes={t.totalBytes} />
              </span>
            </div>
          ))}
        </div>
      </div>

      <div className="overflow-hidden rounded-xl border border-border bg-surface">
        <div className="flex items-baseline justify-between border-b border-border px-4 py-2.5">
          <span className="text-xs font-medium text-text-secondary">{tt("本地模型")}</span>
          <span className="text-2xs text-text-muted">
            {assets.models.length} · {formatBytes(assets.modelBytes)}
          </span>
        </div>
        <div className="divide-y divide-border/70">
          {assets.models.length === 0 && <div className="px-4 py-6 text-center text-xs text-text-muted">{tt("未发现本地模型")}</div>}
          {assets.models.map((m) => (
            <div key={m.path} className="flex items-center justify-between gap-3 px-4 py-3">
              <span className="min-w-0">
                <span className="block truncate text-sm font-medium">{m.name}</span>
                <Hint content={m.path}><span className="block truncate text-2xs text-text-muted">
                  {RUNTIME_NAMES[m.runtime] ?? m.runtime} · {m.path}
                </span></Hint>
              </span>
              <span className="shrink-0 text-2xs text-text-muted">{tt("{n} 个文件", { n: m.fileCount })}</span>
              <span className="w-20 shrink-0 text-right text-sm tabular">
                <SizeText bytes={m.sizeBytes} />
              </span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
