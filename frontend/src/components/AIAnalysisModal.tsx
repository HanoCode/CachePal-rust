import { X, ExternalLink, Check, AlertTriangle, Info } from "lucide-react";
import { Modal } from "@/components/Modal";
import { Button } from "@/components/Button";
import { useT } from "@/lib/i18n";
import type { SystemAnalysisResult, SystemSuggestion } from "@/services/types";

interface AIAnalysisModalProps {
  open: boolean;
  onClose: () => void;
  result: SystemAnalysisResult | null;
  onApplySuggestion?: (suggestion: SystemSuggestion) => void;
}

export function AIAnalysisModal({ open, onClose, result, onApplySuggestion }: AIAnalysisModalProps) {
  const t = useT();

  if (!result) return null;

  const getConfidenceColor = (confidence: number) => {
    if (confidence >= 80) return "text-regenerable";
    if (confidence >= 60) return "text-redownload";
    return "text-destructive";
  };

  const getConfidenceLabel = (confidence: number) => {
    if (confidence >= 80) return t("高可信度");
    if (confidence >= 60) return t("中等可信度");
    return t("建议谨慎参考");
  };

  const handleApplySuggestion = (suggestion: SystemSuggestion) => {
    if (onApplySuggestion) {
      onApplySuggestion(suggestion);
    }
    
    // 根据action类型处理
    switch (suggestion.action) {
      case "navigate_to":
        window.dispatchEvent(new CustomEvent("navigate", { 
          detail: { target: suggestion.target }
        }));
        break;
      case "run_scan":
        window.dispatchEvent(new CustomEvent("scan", { 
          detail: { type: suggestion.target }
        }));
        break;
      case "apply_optimization":
        window.dispatchEvent(new CustomEvent("apply-optimization", { 
          detail: { id: suggestion.target }
        }));
        break;
    }
    
    onClose();
  };

  return (
    <Modal 
      open={open} 
      onClose={onClose} 
      label={t("AI 分析结果")}
      width={640}
      closeOnBackdropClick={true}
    >
      <div className="flex flex-col gap-5">
        {/* 头部 */}
        <div className="flex items-start justify-between">
          <div className="flex items-center gap-3">
            <div className="flex size-10 items-center justify-center rounded-full bg-accent-soft text-accent">
              <Check size={20} />
            </div>
            <div>
              <h2 className="text-lg font-semibold">{t("AI 分析完成")}</h2>
              <p className="text-sm text-text-muted">
                {t("基于系统真实数据的个性化建议")}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="focus-ring interactive rounded-lg p-2 text-text-muted hover:bg-surface-2 hover:text-text"
            aria-label={t("关闭")}
          >
            <X size={18} />
          </button>
        </div>

        {/* 分析摘要 */}
        <div className="rounded-xl border border-border bg-surface-2 p-4">
          <div className="flex items-center gap-2">
            <Info size={16} className="text-accent" />
            <h3 className="text-sm font-medium">{t("分析摘要")}</h3>
          </div>
          <div className="mt-2 text-sm leading-relaxed text-text-secondary">
            {result.analysis || t("未生成分析文本")}
          </div>
        </div>

        {/* 关键指标（如果有） */}
        {result.metrics && (
          <div className="grid grid-cols-2 gap-3">
            {Object.entries(result.metrics).map(([key, value]) => (
              <div key={key} className="rounded-lg border border-border bg-surface p-3">
                <div className="text-xs text-text-muted">{t(key)}</div>
                <div className="mt-1 text-lg font-semibold tabular">{value}</div>
              </div>
            ))}
          </div>
        )}

        {/* 具体建议 */}
        <div>
          <div className="mb-3 flex items-center gap-2">
            <AlertTriangle size={16} className="text-redownload" />
            <h3 className="text-sm font-medium">{t("具体建议")}</h3>
            <span className="text-xs text-text-muted">
              {t("共 {n} 项", { n: result.suggestions.length })}
            </span>
          </div>
          
          <div className="space-y-3">
            {result.suggestions.map((suggestion, index) => (
              <div 
                key={index} 
                className="rounded-xl border border-border bg-surface p-4 transition-colors hover:border-accent/30"
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="text-sm font-medium">{suggestion.title}</span>
                      <span className={`text-xs ${getConfidenceColor(suggestion.confidence)}`}>
                        {getConfidenceLabel(suggestion.confidence)}
                      </span>
                    </div>
                    <p className="mt-1 text-xs leading-relaxed text-text-muted">
                      {suggestion.description}
                    </p>
                  </div>
                  
                  <div className="flex shrink-0 flex-col gap-2">
                    <Button
                      size="sm"
                      variant="primary"
                      onClick={() => handleApplySuggestion(suggestion)}
                      className="whitespace-nowrap"
                    >
                      {suggestion.action === "navigate_to" && t("前往查看")}
                      {suggestion.action === "run_scan" && t("开始扫描")}
                      {suggestion.action === "apply_optimization" && t("立即应用")}
                      {suggestion.action === "show_details" && t("查看详情")}
                      <ExternalLink size={12} className="ml-1" />
                    </Button>
                  </div>
                </div>
              </div>
            ))}
          </div>
        </div>

        {/* 免责声明 */}
        <div className="rounded-lg bg-surface-2 p-3 text-xs text-text-muted">
          <p className="leading-relaxed">
            {t("AI 分析基于系统当前状态和通用优化原则，建议仅供参考。在应用更改前请确认了解可能的影响。")}
          </p>
        </div>
      </div>
    </Modal>
  );
}