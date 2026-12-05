import { useState, useCallback } from "react";
import { Sparkles, Loader2, Check, X, ThumbsUp, RefreshCw } from "lucide-react";
import { Button } from "@/components/Button";
import { AIExplainPanel, type ExplainSubject } from "@/components/AIExplainPanel";
import { sanitizeFacts } from "@/services/aiChat";
import { useT } from "@/lib/i18n";
import {
  analyzeAISnapshot,
  analyzeAISnapshotFromResult,
  feedbackAISnapshot,
  analyzeAICross,
  type AIAnalysisCrossPart,
  type AIAnalysisAdvice,
  type AIAnalysisRequest,
  type AIAnalysisResult,
} from "@/services/api";

/**
 * 通用 AI 分析卡片。
 *
 * 使用方式：把某个功能域扫描出的脱敏元数据交给后端，展示返回的只读建议。
 * 建议动作经过后端白名单与前端白名单双重校验；点击建议会调用 `onAdvice`
 * 让上层执行（导航/查看详情/重新扫描），绝不会直接触发删除。
 *
 * 两种输入模式：
 * - `mode: "items"`：传已构造好的脱敏事实列表（不含路径）。
 * - `mode: "result"`：传该域已有的扫描结果对象，后端按域做字段/路径脱敏。
 */
export function AIAnalysisCard({
  domain,
  userGoal,
  mode = "items",
  scanResult,
  items,
  onAdvice,
  disabled,
  compact = false,
  crossParts,
}: {
  domain: AIAnalysisRequest["domain"];
  userGoal?: string;
  mode?: "items" | "result";
  /** mode=result 时传入扫描结果对象（含路径），后端负责脱敏 */
  scanResult?: unknown;
  /** mode=items 时传入脱敏事实（不含路径） */
  items?: AIAnalysisRequest["items"];
  onAdvice?: (advice: AIAnalysisAdvice) => void;
  disabled?: boolean;
  compact?: boolean;
  /** 跨域组合：传入多个域的脱敏事实，走组合分析（优先于 mode）。 */
  crossParts?: AIAnalysisCrossPart[];
}) {
  const t = useT();
  const [loading, setLoading] = useState(false);
  const [result, setResult] = useState<AIAnalysisResult | null>(null);
  const [error, setError] = useState("");
  const [feedback, setFeedback] = useState<Set<number>>(new Set());
  const [explain, setExplain] = useState<ExplainSubject | null>(null);

  const running = loading;
  const explainSource = items?.length ? items : scanResult;
  const explainFacts = sanitizeFacts(explainSource, 8);
  const explainSubject: ExplainSubject | null = explainFacts.length
    ? { title: `${domain} · 共 ${explainFacts.length} 项扫描结果`, facts: { items: explainFacts } }
    : null;

  const run = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const value = crossParts
        ? await analyzeAICross(crossParts, userGoal)
        : mode === "result"
          ? await analyzeAISnapshotFromResult(domain, scanResult)
          : await analyzeAISnapshot({
              domain,
              userGoal,
              items: items ?? [],
            } satisfies AIAnalysisRequest);
      setResult(value);
      if (value.status === "disabled") {
        setError(t("AI 未启用：请在设置 → AI 工具中开启并配置模型"));
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [crossParts, mode, domain, userGoal, scanResult, items, t]);

  const apply = (advice: AIAnalysisAdvice) => {
    onAdvice?.(advice);
  };

  const sendFeedback = async (index: number, useful: boolean) => {
    if (!result) return;
    try {
      await feedbackAISnapshot(result.snapshotId, result.domain, useful, index);
      setFeedback((prev) => new Set(prev).add(index));
    } catch {
      /* 反馈失败不影响分析结果展示 */
    }
  };

  const adviceButton = (advice: AIAnalysisAdvice) => {
    const label =
      advice.action === "navigate_to"
        ? t("前往查看")
        : advice.action === "show_details"
          ? t("查看详情")
          : advice.action === "run_scan"
            ? t("重新扫描")
            : t("查看");
    return label;
  };

  return (
    <div className="card flex flex-col gap-3 p-4">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 text-sm font-medium text-text">
          <Sparkles size={15} className="text-accent" />
          {t("AI 分析")}
        </div>
        <div className="flex items-center gap-1">
          {explainSubject && (
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setExplain(explainSubject)}
              aria-label={t("AI 解读")}
            >
              <Sparkles size={14} />
              {t("AI 解读")}
            </Button>
          )}
          {result && !running && (
            <Button variant="ghost" size="sm" onClick={run} aria-label={t("重新分析")}>
              <RefreshCw size={14} />
            </Button>
          )}
          <Button
            variant={result ? "ghost" : "secondary"}
            size="sm"
            onClick={run}
            disabled={running || disabled}
          >
            {running ? (
              <Loader2 size={14} className="animate-spin" />
            ) : result ? (
              <RefreshCw size={14} />
            ) : (
              <Sparkles size={14} />
            )}
            {running ? t("分析中…") : result ? t("重新分析") : t("分析结果")}
          </Button>
        </div>
      </div>

      {error && (
        <p className="text-xs leading-relaxed text-destructive">{error}</p>
      )}

      {result && !error && (
        <>
          <p className="text-xs leading-relaxed text-text-secondary">{result.analysis}</p>
          {result.suggestions.length > 0 && (
            <ul className="flex flex-col gap-1.5">
              {result.suggestions.slice(0, compact ? 2 : 4).map((advice, i) => (
                <li
                  key={`${advice.title}-${i}`}
                  className="flex items-start justify-between gap-2 rounded-lg border border-border bg-surface-2 px-2.5 py-2"
                >
                  <div className="min-w-0">
                    <p className="truncate text-xs font-medium text-text">{advice.title}</p>
                    <p className="mt-0.5 line-clamp-2 text-2xs leading-relaxed text-text-muted">
                      {advice.description}
                    </p>
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    {onAdvice ? (
                      <Button variant="secondary" size="sm" onClick={() => apply(advice)}>
                        {adviceButton(advice)}
                      </Button>
                    ) : (
                      <span className="text-2xs text-text-muted">{adviceButton(advice)}</span>
                    )}
                    <div className="flex items-center gap-1 text-text-muted">
                      <button
                        type="button"
                        aria-label={t("有帮助")}
                        disabled={feedback.has(i)}
                        onClick={() => void sendFeedback(i, true)}
                        className="focus-ring interactive rounded p-0.5 hover:text-accent"
                      >
                        {feedback.has(i) ? <Check size={12} /> : <ThumbsUp size={12} />}
                      </button>
                      <button
                        type="button"
                        aria-label={t("没帮助")}
                        disabled={feedback.has(i)}
                        onClick={() => void sendFeedback(i, false)}
                        className="focus-ring interactive rounded p-0.5 hover:text-destructive"
                      >
                        <X size={12} />
                      </button>
                    </div>
                  </div>
                </li>
              ))}
            </ul>
          )}
          {result.suggestions.length === 0 && (
            <p className="text-xs text-text-muted">{t("没有可执行的建议")}</p>
          )}
          <p className="flex items-center gap-1 text-2xs text-text-muted">
            <span className={result.source === "ai" ? "text-accent" : ""}>
              {result.source === "ai" ? t("AI 生成") : t("本地提示")}
            </span>
            {(result.uncertainties?.length ?? 0) > 0 && (
              <span> · {t("存在不确定性")}</span>
            )}
          </p>
        </>
      )}
      {explain && <AIExplainPanel subject={explain} onClose={() => setExplain(null)} />}
    </div>
  );
}