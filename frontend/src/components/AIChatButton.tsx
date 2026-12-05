import { Loader2, MessageSquare } from "lucide-react";
import { useT } from "@/lib/i18n";
import { useAIAnalysisStore } from "@/stores/aiAnalysisStore";

/** 顶栏 AI 助手入口：点击切到独立页面，不再打开弹窗。 */
export function AIChatButton({ onOpenChat }: { onOpenChat: () => void }) {
  const t = useT();
  const analyzing = useAIAnalysisStore((s) => s.analyzing);

  return (
    <button
      type="button"
      onClick={onOpenChat}
      aria-label={t("AI 助手")}
      style={{ ["--wails-draggable" as string]: "no-drag" }}
      className="focus-ring interactive group mr-1 flex h-[var(--control-h)] items-center gap-1.5 rounded-lg px-2 text-xs text-text-secondary hover:bg-accent-soft hover:text-accent"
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
  );
}
