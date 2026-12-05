import { Check, Copy, Loader2, Sparkles, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useT } from "@/lib/i18n";
import { explainMessages, streamAiChat } from "@/services/aiChat";

export interface ExplainSubject {
  title: string;
  /** 已脱敏元数据：名称、分类、体积、数量、风险等，不含路径与文件内容。 */
  facts: Record<string, unknown>;
}

/** 扫描结果悬浮解读卡：四段式、真实流式、关闭即取消请求。 */
export function AIExplainPanel({ subject, onClose }: { subject: ExplainSubject | null; onClose: () => void }) {
  const t = useT();
  const [text, setText] = useState("");
  const [reasoning, setReasoning] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);
  const abortRef = useRef<AbortController | null>(null);
  const key = subject ? JSON.stringify(subject) : "";

  useEffect(() => {
    if (!subject) return;
    const controller = new AbortController();
    abortRef.current = controller;
    setText("");
    setReasoning("");
    setError("");
    setCopied(false);
    setBusy(true);
    void streamAiChat(
      explainMessages({ title: subject.title, ...subject.facts }),
      (delta) => {
        if (delta.kind === "reasoning") setReasoning((prev) => prev + delta.text);
        else setText((prev) => prev + delta.text);
      },
      controller.signal,
    )
      .catch((cause: unknown) => {
        if (controller.signal.aborted) return;
        const message = cause instanceof Error ? cause.message : String(cause);
        setError(message === "已取消" ? "" : `AI 解读失败：${message}`);
      })
      .finally(() => {
        if (!controller.signal.aborted) setBusy(false);
      });
    return () => controller.abort();
    // key 是 subject 的稳定序列化，避免父组件重渲染重复请求。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  if (!subject) return null;

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1200);
    } catch {
      setCopied(false);
    }
  };

  return (
    <div
      role="dialog"
      aria-label={t("AI 解读")}
      className="fixed bottom-20 right-6 z-50 flex max-h-[60vh] w-[380px] flex-col rounded-xl border border-border bg-surface shadow-xl"
    >
      <div className="flex items-center justify-between border-b border-border px-3 py-2">
        <div className="flex items-center gap-1.5 text-sm font-medium">
          <Sparkles size={15} className="text-accent" aria-hidden="true" />
          {t("AI 解读")}
        </div>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => void copy()}
            disabled={!text}
            aria-label={t("复制")}
            className="focus-ring interactive rounded p-1 text-text-muted hover:text-accent disabled:opacity-40"
          >
            {copied ? <Check size={14} /> : <Copy size={14} />}
          </button>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("关闭")}
            className="focus-ring interactive rounded p-1 text-text-muted hover:text-accent"
          >
            <X size={15} />
          </button>
        </div>
      </div>
      <div className="border-b border-border px-3 py-1.5 text-xs text-text-muted">{subject.title}</div>
      <div className="min-h-[120px] flex-1 overflow-y-auto px-3 py-2 text-sm leading-relaxed text-text-secondary">
        {reasoning && <p className="mb-2 whitespace-pre-wrap text-xs text-text-muted">{reasoning}</p>}
        {text && <p className="whitespace-pre-wrap">{text}</p>}
        {busy && !text && (
          <span className="flex items-center gap-1.5 text-xs text-text-muted">
            <Loader2 size={13} className="animate-spin" />{t("解读中…")}
          </span>
        )}
        {error && <p className="text-xs text-destructive">{error}</p>}
      </div>
      <div className="border-t border-border px-3 py-1.5 text-2xs text-text-muted">{t("AI 仅供参考")}</div>
    </div>
  );
}
