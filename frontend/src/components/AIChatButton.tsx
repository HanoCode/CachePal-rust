import { ArrowUp, Bot, Loader2, MessageSquare } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useT } from "@/lib/i18n";
import { Modal } from "@/components/Modal";
import { AIAnalysisModal } from "@/components/AIAnalysisModal";
import { useAIAnalysisStore } from "@/stores/aiAnalysisStore";
import type { SystemAnalysisRequest, SystemAnalysisResult, SystemSuggestion } from "@/services/types";

interface PresetItem {
  label: string;
  prompt: string;
  analysisType: SystemAnalysisRequest["analysisType"];
  description: string;
  icon: string;
}

interface ChatMessage {
  id: string;
  role: "user" | "assistant";
  text: string;
  result?: SystemAnalysisResult;
}

/** 顶栏 AI 助手入口：图标 + 文字，图标用主题色；点击打开对话弹窗。 */
export function AIChatButton({ onSuggestionAction }: { onSuggestionAction: (action: string, target: string) => void }) {
  const t = useT();
  const [chatOpen, setChatOpen] = useState(false);
  const [detailOpen, setDetailOpen] = useState(false);
  const [detailResult, setDetailResult] = useState<SystemAnalysisResult | null>(null);
  const [draft, setDraft] = useState("");
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [streamText, setStreamText] = useState("");
  const [waiting, setWaiting] = useState(false);
  const [actionPending, setActionPending] = useState<string | null>(null);
  const streamTimer = useRef<number | null>(null);
  const logRef = useRef<HTMLDivElement | null>(null);

  const { analyzing, analyze, clearResult } = useAIAnalysisStore();

  const presets: PresetItem[] = [
    {
      label: t("电脑启动慢，帮我分析"),
      prompt: t("请分析我的电脑启动速度，检查启动项、开机应用和历史启动时间"),
      analysisType: "startup/slow",
      description: t("分析启动项对启动速度的影响"),
      icon: "🚀"
    },
    {
      label: t("系统卡顿，怎么优化"),
      prompt: t("检查当前系统资源占用，分析可能的性能瓶颈并提供优化建议"),
      analysisType: "performance/bottleneck",
      description: t("识别系统性能瓶颈"),
      icon: "⚡"
    },
    {
      label: t("内存不足，怎么释放"),
      prompt: t("分析当前内存使用情况，识别内存泄漏和高占用应用，提供优化建议"),
      analysisType: "memory/optimize",
      description: t("内存使用优化"),
      icon: "🧠"
    },
    {
      label: t("电池耗电快，怎么优化"),
      prompt: t("分析电池使用情况，识别耗电应用和设置，提供省电建议"),
      analysisType: "battery/optimize",
      description: t("电池续航优化"),
      icon: "🔋"
    },
    {
      label: t("哪些缓存可以安全清理"),
      prompt: t("分析当前系统中的缓存文件，识别哪些可以安全清理且不影响使用"),
      analysisType: "cleanup/safe",
      description: t("推荐可安全清理的缓存"),
      icon: "🧹"
    },
    {
      label: t("磁盘空间不足怎么办"),
      prompt: t("检查磁盘空间使用情况，识别大文件和可清理的项目"),
      analysisType: "storage/low",
      description: t("分析磁盘空间占用"),
      icon: "💾"
    },
    {
      label: t("应用太多，哪些可以卸载"),
      prompt: t("分析已安装应用的使用情况和占用空间，推荐可卸载的应用"),
      analysisType: "apps/uninstall",
      description: t("推荐可卸载的应用程序"),
      icon: "🗑️"
    },
    {
      label: t("优化隐私设置"),
      prompt: t("检查当前隐私设置，识别可优化的安全选项"),
      analysisType: "privacy/optimize",
      description: t("隐私和安全建议"),
      icon: "🔒"
    },
    {
      label: t("网络速度慢，怎么优化"),
      prompt: t("分析网络连接状态，识别网络问题和优化建议"),
      analysisType: "network/optimize",
      description: t("网络连接优化"),
      icon: "🌐"
    }
  ];

  const stopStream = () => {
    if (streamTimer.current !== null) window.clearInterval(streamTimer.current);
    streamTimer.current = null;
    setStreamText("");
  };

  useEffect(() => () => {
    if (streamTimer.current !== null) window.clearInterval(streamTimer.current);
  }, []);

  useEffect(() => {
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [messages, streamText, waiting]);

  const runAnalysis = async (prompt: string, analysisType: SystemAnalysisRequest["analysisType"]) => {
    if (analyzing || waiting) return;
    stopStream();
    setDraft("");
    setMessages((prev) => [
      ...prev,
      { id: `u-${Date.now()}-${Math.random()}`, role: "user", text: prompt },
    ]);
    setWaiting(true);
    clearResult();

    const result = await analyze({ analysisType, context: prompt });
    if (!result) {
      setWaiting(false);
      return;
    }

    const full = result.analysis;
    const finish = () => {
      stopStream();
      setWaiting(false);
      setMessages((prev) => [
        ...prev,
        { id: `a-${Date.now()}-${Math.random()}`, role: "assistant", text: full, result },
      ]);
    };
    if (!full) {
      finish();
      return;
    }
    let index = 0;
    streamTimer.current = window.setInterval(() => {
      index = Math.min(index + 2, full.length);
      setStreamText(full.slice(0, index));
      if (index >= full.length) finish();
    }, 16);
  };

  const submit = () => {
    const text = draft.trim();
    if (!text) return;
    void runAnalysis(text, "custom");
  };

  const handleApplySuggestion = (suggestion: SystemSuggestion) => {
    const known = ["navigate_to", "run_scan", "apply_optimization"].includes(suggestion.action);
    setActionPending(`${suggestion.action}:${suggestion.target}`);
    if (known) onSuggestionAction(suggestion.action, suggestion.target);
    // 动效反馈：按钮短暂保持按下态，再关闭弹窗执行导航/扫描。
    window.setTimeout(() => {
      setActionPending(null);
      setDetailOpen(false);
      setChatOpen(false);
    }, 180);
  };

  const busy = analyzing || waiting;

  return (
    <>
      <button
        type="button"
        onClick={() => setChatOpen(true)}
        disabled={analyzing}
        aria-label={t("AI 助手")}
        style={{ ["--wails-draggable" as string]: "no-drag" }}
        className="focus-ring interactive group mr-1 flex h-[var(--control-h)] items-center gap-1.5 rounded-lg px-2 text-xs text-text-secondary hover:bg-accent-soft hover:text-accent disabled:cursor-wait disabled:opacity-50"
      >
        {analyzing ? (
          <Loader2 size={15} className="animate-spin text-accent" />
        ) : (
          <MessageSquare
            size={15}
            className="text-accent transition-transform duration-[var(--motion-base)] ease-[var(--motion-ease)] group-hover:-rotate-12 group-hover:scale-110"
            aria-hidden="true"
          />
        )}
        <span>{analyzing ? t("分析中…") : t("AI 助手")}</span>
      </button>

      <Modal
        open={chatOpen}
        onClose={() => { stopStream(); setChatOpen(false); }}
        label={t("CachePal AI 助手")}
        width={720}
      >
        <div className="flex flex-col gap-4">
          <div className="flex items-center gap-3 pr-8">
            <div className="flex size-9 shrink-0 items-center justify-center rounded-full bg-accent-soft text-accent">
              <Bot size={18} />
            </div>
            <div className="min-w-0">
              <h2 className="text-lg font-semibold">{t("CachePal AI 助手")}</h2>
              <p className="text-xs text-text-muted">{t("选择常见问题或描述你的需求")}</p>
            </div>
          </div>

          {/* 对话 / 流式输出区 */}
          <div ref={logRef} className="h-52 overflow-y-auto rounded-xl border border-border bg-surface-2/40 p-3">
            {messages.length === 0 && !busy && !streamText ? (
              <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
                <Bot size={24} className="text-accent" aria-hidden="true" />
                <div className="text-sm font-medium">{t("有什么想一起理清楚的？")}</div>
                <div className="text-xs text-text-muted">{t("描述你的问题，或从下方常见问题开始")}</div>
              </div>
            ) : (
              <div className="space-y-3">
                {messages.map((msg) => (
                  <div key={msg.id} className={`flex ${msg.role === "user" ? "justify-end" : "justify-start"}`}>
                    <div className={`max-w-[88%] rounded-xl px-3 py-2 text-sm leading-relaxed ${
                      msg.role === "user"
                        ? "bg-accent-soft text-text"
                        : "border border-border bg-surface text-text-secondary"
                    }`}>
                      <p className="whitespace-pre-wrap">{msg.text}</p>
                      {msg.result && msg.result.suggestions.length > 0 && (
                        <div className="mt-2 space-y-1.5 border-t border-border pt-2">
                          {msg.result.suggestions.slice(0, 2).map((s, i) => (
                            <div key={i} className="flex items-start justify-between gap-2 text-xs">
                              <span className="min-w-0 flex-1 truncate">{s.title}</span>
                              <button
                                type="button"
                                onClick={() => handleApplySuggestion(s)}
                                disabled={actionPending !== null}
                                className={`focus-ring interactive flex shrink-0 items-center gap-1 text-accent transition-transform hover:underline active:scale-95 disabled:opacity-60 ${
                                  actionPending === `${s.action}:${s.target}` ? "scale-95 opacity-60" : ""
                                }`}
                              >
                                {actionPending === `${s.action}:${s.target}` && (
                                  <Loader2 size={12} className="animate-spin" />
                                )}
                                {s.action === "navigate_to" && t("前往查看")}
                                {s.action === "run_scan" && t("开始扫描")}
                                {s.action === "apply_optimization" && t("立即应用")}
                                {s.action === "show_details" && t("查看详情")}
                              </button>
                            </div>
                          ))}
                          <button
                            type="button"
                            onClick={() => { setDetailResult(msg.result ?? null); setDetailOpen(true); }}
                            className="focus-ring interactive text-xs text-accent hover:underline"
                          >
                            {t("查看完整建议")}
                          </button>
                        </div>
                      )}
                    </div>
                  </div>
                ))}
                {busy && (
                  <div className="flex items-center gap-2 text-xs text-text-muted">
                    <Loader2 size={14} className="animate-spin text-accent" />
                    {t("分析中…")}
                  </div>
                )}
                {streamText && (
                  <div className="flex justify-start">
                    <div className="max-w-[88%] rounded-xl border border-border bg-surface px-3 py-2 text-sm leading-relaxed text-text-secondary">
                      <p className="whitespace-pre-wrap">
                        {streamText}
                        <span className="ml-0.5 inline-block h-3.5 w-1.5 animate-pulse bg-accent align-middle" />
                      </p>
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>

          {/* 常见问题：横向滚动 */}
          <div>
            <h3 className="mb-2 text-xs font-medium uppercase tracking-wider text-text-muted">
              {t("常见问题")}
            </h3>
            <div className="flex h-[84px] snap-x gap-2 overflow-x-auto overflow-y-hidden [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
              {presets.map((preset, i) => (
                <button
                  key={i}
                  type="button"
                  onClick={() => void runAnalysis(preset.prompt, preset.analysisType)}
                  disabled={busy}
                  className="focus-ring interactive flex h-full min-w-[190px] max-w-[210px] shrink-0 snap-start flex-col gap-1 rounded-lg border border-border bg-surface p-3 text-left transition-all hover:border-accent/30 hover:bg-surface-2 disabled:opacity-50"
                >
                  <div className="flex items-center gap-1.5">
                    <span className="text-sm" aria-hidden="true">{preset.icon}</span>
                    <span className="truncate text-xs font-medium">{preset.label}</span>
                  </div>
                  <p className="text-xs text-text-muted line-clamp-2">{preset.description}</p>
                </button>
              ))}
            </div>
          </div>

          {/* 发送区 */}
          <div className="rounded-xl border border-border bg-surface-2/40 p-2 transition-colors focus-within:border-accent/40">
            <textarea
              rows={2}
              value={draft}
              disabled={busy}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  submit();
                }
              }}
              placeholder={t("描述你的问题，按 Enter 发送")}
              aria-label={t("描述你的问题")}
              className="w-full resize-none bg-transparent px-2 py-1.5 text-sm leading-relaxed text-text outline-none placeholder:text-text-muted disabled:opacity-50"
            />
            <div className="flex items-center justify-between gap-2 px-1 pb-0.5">
              <span className="text-2xs text-text-muted">{t("Enter 发送 · Shift+Enter 换行")}</span>
              <div className="flex items-center gap-2">
                <span className="text-2xs text-text-muted">{t("AI 分析")}</span>
                <button
                  type="button"
                  onClick={submit}
                  disabled={!draft.trim() || busy}
                  aria-label={t("发送")}
                  className="focus-ring interactive flex size-7 items-center justify-center rounded-full bg-accent text-white disabled:opacity-40"
                >
                  {busy ? <Loader2 size={14} className="animate-spin" /> : <ArrowUp size={15} />}
                </button>
              </div>
            </div>
          </div>
        </div>
      </Modal>

      <AIAnalysisModal
        open={detailOpen}
        onClose={() => setDetailOpen(false)}
        result={detailResult}
        onApplySuggestion={handleApplySuggestion}
      />
    </>
  );
}
