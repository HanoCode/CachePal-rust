import { useEffect, useState } from "react";
import { Sparkles, RefreshCw } from "lucide-react";
import { AiExplainService } from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import { Button } from "@/components/Button";
import { useSettingsStore } from "@/stores/settingsStore";
import { useT } from "@/lib/i18n";

/**
 * 扫描级 AI 摘要卡：只读解释，不给清理建议。
 * AI 未启用 / 未配置模型时不渲染；无扫描或未配置时可点击生成。
 */
export function HealthSummaryCard() {
  const t = useT();
  const aiOn = useSettingsStore((s) => s.settings.aiExplain);
  const hasModel = Boolean(useSettingsStore((s) => s.settings.aiModel));
  const [text, setText] = useState("");
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    let alive = true;
    if (!aiOn || !hasModel) return;
    void AiExplainService.ExplainSummary().then((res) => {
      if (alive) setText(res ?? "");
    }).catch(() => {
      /* AI 摘要失败保持空态，不影响扫描结果 */
    });
    return () => { alive = false; };
  }, [aiOn, hasModel]);

  const regenerate = () => {
    setLoading(true);
    void AiExplainService.ExplainSummary().then((res) => {
      setText(res ?? "");
      setLoading(false);
    }).catch(() => setLoading(false));
  };

  if (!aiOn || !hasModel) return null;

  return (
    <div className="card p-4">
      <div className="flex items-center gap-2">
        <Sparkles size={15} className="text-accent" />
        <span className="text-sm font-medium">{t("AI 磁盘摘要")}</span>
        <Button variant="ghost" className="ml-auto" onClick={regenerate} disabled={loading} icon={RefreshCw}>
          {loading ? t("生成中…") : t("重新生成")}
        </Button>
      </div>
      {text ? (
        <p className="mt-2 whitespace-pre-wrap text-xs leading-relaxed text-text-secondary">{text}</p>
      ) : (
        <p className="mt-2 text-xs text-text-muted">{t("暂无摘要：先完成一次扫描，或检查 AI 配置。")}</p>
      )}
      <p className="mt-2 border-t border-border pt-2 text-2xs text-text-muted">
        {t("AI 仅解释事实与变化，不会替你决定清理什么。")}
      </p>
    </div>
  );
}
