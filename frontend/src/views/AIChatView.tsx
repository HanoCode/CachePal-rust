import { ArrowUp, Bot, Loader2, RefreshCw, ScanLine, Square } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useT } from "@/lib/i18n";
import { ToolPageShell } from "@/components/ToolPageShell";
import {
  assistantMessages,
  fetchAssistantFacts,
  streamAiChat,
  type AssistantFacts,
  type AiChatMessage,
} from "@/services/aiChat";
import type { ScanState } from "@/services/types";
import { useScanStore } from "@/stores/scanStore";

interface ChatMessage {
  id: string;
  role: "user" | "assistant";
  text: string;
  error?: boolean;
  /** 模型因缺扫描事实无法作答：附带「扫描并继续分析」按钮。 */
  pendingScan?: boolean;
  pendingQuestion?: string;
}

/** 系统提示要求事实为空时明确说明；据此把这类回答变成可续跑的引导。 */
const NO_SCAN_HINT = /暂无扫描结果|尚未扫描|需先执行扫描|没有扫描结果|no scan/i;

function waitForScanState(): Promise<ScanState> {
  return new Promise((resolve) => {
    let unsub: () => void = () => undefined;
    unsub = useScanStore.subscribe((state) => {
      if (state.state !== "scanning") {
        unsub();
        resolve(state.state);
      }
    });
    const current = useScanStore.getState().state;
    if (current !== "scanning") {
      unsub();
      resolve(current);
    }
  });
}

/** AI 助手：直接走 Rig 真流式，不读 Wails 兼容层的固定建议。 */
export function AIChatView() {
  const t = useT();
  const [draft, setDraft] = useState("");
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [streamText, setStreamText] = useState("");
  const [reasoning, setReasoning] = useState("");
  const [statusText, setStatusText] = useState("");
  const [busy, setBusy] = useState(false);
  const [scanRunning, setScanRunning] = useState(false);
  const [facts, setFacts] = useState<AssistantFacts | null>(null);
  const abortRef = useRef<AbortController | null>(null);
  const logRef = useRef<HTMLDivElement | null>(null);

  const presets = [
    { label: t("电脑启动慢，帮我分析"), prompt: t("请分析我的电脑启动速度，检查启动项、开机应用和历史启动时间"), icon: "🚀" },
    { label: t("系统卡顿，怎么优化"), prompt: t("检查当前系统资源占用，分析可能的性能瓶颈并提供优化建议"), icon: "⚡" },
    { label: t("内存不足，怎么释放"), prompt: t("分析当前内存使用情况，识别高占用应用并提供优化建议"), icon: "🧠" },
    { label: t("电池耗电快，怎么优化"), prompt: t("分析电池使用情况，识别耗电应用和设置"), icon: "🔋" },
    { label: t("哪些缓存可以安全清理"), prompt: t("分析当前系统中的缓存文件，识别哪些可以安全处理"), icon: "🧹" },
    { label: t("磁盘空间不足怎么办"), prompt: t("检查磁盘空间使用情况，识别大文件和可处理的项目"), icon: "💾" },
    { label: t("你是什么模型？能做什么？"), prompt: t("你是什么模型？能基于当前扫描事实帮我做什么？"), icon: "🤖" },
  ];

  useEffect(() => {
    void fetchAssistantFacts().then(setFacts).catch(() => setFacts(null));
  }, []);

  // 扫描可能在别的页面触发；完成后同步事实，避免助手停留在旧空态。
  useEffect(() => useScanStore.subscribe((state, prev) => {
    if (prev.state === "scanning" && state.state === "done") {
      void fetchAssistantFacts().then(setFacts).catch(() => undefined);
    }
  }), []);

  useEffect(() => {
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [messages, streamText, reasoning, statusText, busy, scanRunning]);

  useEffect(() => () => abortRef.current?.abort(), []);

  const run = async (
    question: string,
    options?: { facts?: AssistantFacts | null; skipUserMessage?: boolean },
  ) => {
    if (busy || !question.trim()) return;
    const effectiveFacts = options?.facts !== undefined ? options.facts : facts;

    abortRef.current?.abort();
    const controller = new AbortController();
    abortRef.current = controller;
    const history: AiChatMessage[] = messages
      .filter((m) => !m.error && !m.pendingScan)
      .slice(-8)
      .map((m) => ({ role: m.role, content: m.text }));
    if (!options?.skipUserMessage) {
      setMessages((prev) => [
        ...prev,
        { id: `u-${Date.now()}`, role: "user", text: question },
      ]);
    }
    setDraft("");
    setStreamText("");
    setReasoning("");
    setStatusText("");
    setBusy(true);

    try {
      const full = await streamAiChat(
        assistantMessages(effectiveFacts, history, question),
        (delta) => {
          if (delta.kind === "reasoning") setReasoning((prev) => prev + delta.text);
          else if (delta.kind === "status") {
            setStatusText(
              delta.text === "scan_start"
                ? t("正在扫描系统缓存…")
                : delta.text === "scan_done"
                  ? t("扫描完成，开始分析…")
                  : delta.text,
            );
          }
          else setStreamText((prev) => prev + delta.text);
        },
        controller.signal,
      );
      // 后端工具可能刚完成一次扫描；同步最新事实供后续问题与页头使用。
      void fetchAssistantFacts().then(setFacts).catch(() => undefined);
      const needsScan = !effectiveFacts?.items.length && NO_SCAN_HINT.test(full);
      setMessages((prev) => [
        ...prev,
        {
          id: `a-${Date.now()}`,
          role: "assistant",
          text: full,
          pendingScan: needsScan,
          pendingQuestion: needsScan ? question : undefined,
        },
      ]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setMessages((prev) => [
        ...prev,
        {
          id: `e-${Date.now()}`,
          role: "assistant",
          text: message === "已取消"
            ? "已停止生成。"
            : `AI 调用失败：${message}。请在 设置 → AI 工具 检查模型与端点。`,
          error: true,
        },
      ]);
    } finally {
      setStreamText("");
      setReasoning("");
      setStatusText("");
      setBusy(false);
      abortRef.current = null;
    }
  };

  const scanCore = async (): Promise<AssistantFacts> => {
    const current = useScanStore.getState();
    if (current.state === "scanning") await waitForScanState();
    else await current.startScan();
    const next = useScanStore.getState();
    if (next.state !== "done") {
      throw new Error(next.error ?? t("扫描未完成，分析已取消。"));
    }
    const latest = await fetchAssistantFacts();
    setFacts(latest);
    return latest;
  };

  /** 扫描完成后自动续跑原问题，不要求用户再发一次。 */
  const scanThenContinue = async (messageId: string, question: string) => {
    if (scanRunning || busy) return;
    setScanRunning(true);
    setMessages((prev) => prev.map((m) => m.id === messageId
      ? { ...m, text: t("正在扫描，完成后自动分析…"), pendingScan: true }
      : m));
    try {
      const latest = await scanCore();
      if (!latest.items.length) {
        setMessages((prev) => prev.map((m) => m.id === messageId
          ? { ...m, text: t("扫描完成，但未发现可分析的缓存候选。"), pendingScan: false }
          : m));
        return;
      }
      setMessages((prev) => prev.map((m) => m.id === messageId
        ? { ...m, text: t("扫描完成，开始分析…"), pendingScan: false }
        : m));
      await run(question, { facts: latest, skipUserMessage: true });
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setMessages((prev) => prev.map((m) => m.id === messageId
        ? { ...m, text: `${t("扫描失败")}：${message}`, pendingScan: false, error: true }
        : m));
    } finally {
      setScanRunning(false);
    }
  };

  /** 页头入口：只扫描并刷新事实，不自动发送问题。 */
  const scanOnly = async () => {
    if (scanRunning || busy) return;
    setScanRunning(true);
    try {
      const latest = await scanCore();
      setMessages((prev) => [
        ...prev,
        {
          id: `s-${Date.now()}`,
          role: "assistant",
          text: latest.items.length
            ? t("扫描完成后已读取 {n} 条事实，可以继续提问。", { n: latest.items.length })
            : t("扫描完成，但未发现可分析的缓存候选。"),
        },
      ]);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setMessages((prev) => [
        ...prev,
        { id: `e-${Date.now()}`, role: "assistant", text: `${t("扫描失败")}：${message}`, error: true },
      ]);
    } finally {
      setScanRunning(false);
    }
  };

  return (
    <ToolPageShell
      title={t("AI 助手")}
      subtitle={facts?.items.length
        ? t("基于 {n} 条扫描事实回答，AI 不会执行清理", { n: facts.items.length })
        : t("尚未读取到扫描事实，可先运行扫描；AI 不会执行清理")}
      actions={!facts?.items.length ? (
        <button
          type="button"
          onClick={() => void scanOnly()}
          disabled={scanRunning || busy}
          className="focus-ring interactive flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-1.5 text-xs text-text-secondary transition-colors hover:border-accent/30 hover:text-accent disabled:opacity-50"
        >
          {scanRunning ? <Loader2 size={12} className="animate-spin" /> : <RefreshCw size={12} />}
          {scanRunning ? t("扫描中") : t("运行扫描")}
        </button>
      ) : undefined}
      divided={false}
      bodyClassName="p-4"
    >
      <div className="flex min-h-[560px] min-w-0 flex-1 flex-col gap-4">
        <div ref={logRef} className="min-h-[240px] flex-1 overflow-y-auto rounded-xl border border-border bg-surface-2/40 p-4">
          {messages.length === 0 && !busy ? (
            <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
              <Bot size={28} className="text-accent" aria-hidden="true" />
              <div className="text-sm font-medium">{t("有什么想一起理清楚的？")}</div>
              <div className="text-xs text-text-muted">{t("描述你的问题，或从下方常见问题开始")}</div>
            </div>
          ) : (
            <div className="space-y-3">
              {messages.map((msg) => (
                <div key={msg.id} className={`flex ${msg.role === "user" ? "justify-end" : "justify-start"}`}>
                  <div className={`max-w-[88%] whitespace-pre-wrap rounded-xl px-3 py-2 text-sm leading-relaxed ${
                    msg.role === "user"
                      ? "bg-accent-soft text-text"
                      : `border border-border bg-surface ${msg.error ? "text-destructive" : "text-text-secondary"}`
                  }`}>
                    {msg.text}
                    {msg.pendingScan && msg.pendingQuestion && (
                      <button
                        type="button"
                        onClick={() => void scanThenContinue(msg.id, msg.pendingQuestion!)}
                        disabled={scanRunning || busy}
                        className="focus-ring interactive mt-2 flex items-center gap-1.5 rounded-md border border-accent/30 bg-accent-soft px-2 py-1 text-xs font-medium text-accent transition-colors hover:bg-accent/15 disabled:opacity-50"
                      >
                        {scanRunning ? <Loader2 size={12} className="animate-spin" /> : <ScanLine size={12} />}
                        {scanRunning ? t("扫描中") : t("扫描并继续分析")}
                      </button>
                    )}
                  </div>
                </div>
              ))}
              {(reasoning || streamText || busy) && (
                <div className="flex justify-start">
                  <div className="max-w-[88%] rounded-xl border border-border bg-surface px-3 py-2 text-sm leading-relaxed text-text-secondary">
                    {statusText && <p className="mb-2 flex items-center gap-1.5 text-xs text-accent"><Loader2 size={12} className="animate-spin" />{statusText}</p>}
                    {reasoning && <p className="mb-2 whitespace-pre-wrap text-xs text-text-muted">{reasoning}</p>}
                    <p className="whitespace-pre-wrap">
                      {streamText}
                      {busy && <span className="ml-0.5 inline-block h-3.5 w-1.5 animate-pulse bg-accent align-middle" />}
                    </p>
                    {busy && !streamText && !reasoning && !statusText && (
                      <span className="flex items-center gap-1.5 text-xs text-text-muted">
                        <Loader2 size={12} className="animate-spin" />{t("AI 正在分析…")}
                      </span>
                    )}
                  </div>
                </div>
              )}
            </div>
          )}
        </div>

        <div>
          <h3 className="mb-2 text-xs font-medium uppercase tracking-wider text-text-muted">{t("常见问题")}</h3>
          <div className="flex h-[84px] snap-x gap-2 overflow-x-auto overflow-y-hidden [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
            {presets.map((preset, i) => (
              <button
                key={i}
                type="button"
                onClick={() => void run(preset.prompt)}
                disabled={busy || scanRunning}
                className="focus-ring interactive flex h-full min-w-[190px] max-w-[210px] shrink-0 snap-start flex-col gap-1 rounded-lg border border-border bg-surface p-3 text-left transition-all hover:border-accent/30 hover:bg-surface-2 disabled:opacity-50"
              >
                <div className="flex items-center gap-1.5">
                  <span className="text-sm" aria-hidden="true">{preset.icon}</span>
                  <span className="truncate text-xs font-medium">{preset.label}</span>
                </div>
              </button>
            ))}
          </div>
        </div>

        <div className="rounded-xl border border-border bg-surface-2/40 p-2 transition-colors focus-within:border-accent/40">
          <textarea
            rows={2}
            value={draft}
            disabled={busy}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                void run(draft);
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
              {busy && (
                <button
                  type="button"
                  onClick={() => abortRef.current?.abort()}
                  aria-label={t("停止生成")}
                  className="focus-ring interactive flex size-7 items-center justify-center rounded-full border border-border text-text-muted hover:text-accent"
                >
                  <Square size={12} />
                </button>
              )}
              <button
                type="button"
                onClick={() => void run(draft)}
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
    </ToolPageShell>
  );
}
