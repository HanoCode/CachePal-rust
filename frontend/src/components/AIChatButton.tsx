import { Bot, MessageSquare, ChevronRight, Loader2 } from "lucide-react";
import { useState, useRef, useEffect } from "react";
import { useT } from "@/lib/i18n";
import { useAIAnalysisStore } from "@/stores/aiAnalysisStore";
import { AIAnalysisModal } from "@/components/AIAnalysisModal";
import type { SystemAnalysisRequest, SystemSuggestion } from "@/services/types";

interface PresetItem {
  label: string;
  prompt: string;
  analysisType: SystemAnalysisRequest["analysisType"];
  description: string;
  icon: string;
}

export function AIChatButton() {
  const t = useT();
  const [open, setOpen] = useState(false);
  const [modalOpen, setModalOpen] = useState(false);
  const dropdownRef = useRef<HTMLDivElement>(null);
  
  const { analyzing, lastResult, error, analyze, clearResult } = useAIAnalysisStore();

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
    }
  ];

  const handlePresetSelect = async (preset: PresetItem) => {
    setOpen(false);
    clearResult();
    
    const request: SystemAnalysisRequest = {
      analysisType: preset.analysisType,
      context: preset.prompt
    };
    
    const result = await analyze(request);
    if (result) {
      setModalOpen(true);
    }
  };

  const handleApplySuggestion = (suggestion: SystemSuggestion) => {
    // 根据建议类型导航到相应页面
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
    
    setModalOpen(false);
  };

  // 点击外部关闭下拉菜单
  useEffect(() => {
    const handleClickOutside = (event: MouseEvent) => {
      if (dropdownRef.current && !dropdownRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    };

    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  return (
    <div className="relative" ref={dropdownRef}>
      <button
        onClick={() => setOpen(!open)}
        disabled={analyzing}
        className={`focus-ring interactive group flex items-center gap-2 rounded-xl bg-gradient-to-r from-accent to-accent/90 px-4 py-2.5 text-sm font-medium text-white shadow-sm transition-all hover:from-accent/90 hover:to-accent/80 disabled:opacity-50 ${
          analyzing ? "cursor-wait" : ""
        }`}
      >
        {analyzing ? (
          <>
            <Loader2 size={16} className="animate-spin" />
            {t("分析中…")}
          </>
        ) : (
          <>
            <MessageSquare size={16} />
            {t("AI 助手")}
            <ChevronRight size={14} className={`transition-transform ${open ? "rotate-90" : ""}`} />
          </>
        )}
      </button>
      
      {open && (
        <div className="absolute left-0 top-full z-50 mt-2 w-96 overflow-hidden rounded-xl border border-border bg-surface shadow-xl animate-in slide-in-from-top-2 fade-in">
          <div className="bg-gradient-to-r from-surface to-surface-2 p-4">
            <div className="flex items-center gap-2">
              <div className="flex size-8 items-center justify-center rounded-full bg-accent-soft text-accent">
                <Bot size={16} />
              </div>
              <div>
                <h3 className="text-sm font-medium">{t("CachePal AI 助手")}</h3>
                <p className="text-xs text-text-muted">
                  {t("选择常见问题或描述你的需求")}
                </p>
              </div>
            </div>
          </div>
          
          <div className="p-4">
            <div className="mb-3">
              <h4 className="text-xs font-medium uppercase tracking-wider text-text-muted">
                {t("常见问题")}
              </h4>
            </div>
            <div className="grid gap-2 sm:grid-cols-2">
              {presets.map((preset, i) => (
                <button
                  key={i}
                  onClick={() => handlePresetSelect(preset)}
                  className="focus-ring interactive group relative flex flex-col items-start gap-1 rounded-lg border border-border bg-surface p-3 text-left transition-all hover:border-accent/30 hover:bg-surface-2"
                >
                  <div className="flex w-full items-start justify-between">
                    <div className="flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className="text-sm" aria-hidden="true">{preset.icon}</span>
                        <span className="text-xs font-medium">{preset.label}</span>
                      </div>
                      <p className="mt-1 text-xs text-text-muted line-clamp-2">
                        {preset.description}
                      </p>
                    </div>
                    <ChevronRight size={12} className="shrink-0 text-text-muted group-hover:text-accent" />
                  </div>
                </button>
              ))}
            </div>
            
            <div className="mt-4 border-t border-border pt-4">
              <div className="text-xs text-text-muted">
                {t("AI 分析基于系统真实数据，提供个性化建议")}
              </div>
            </div>
          </div>
        </div>
      )}
      
      <AIAnalysisModal
        open={modalOpen}
        onClose={() => setModalOpen(false)}
        result={lastResult}
        onApplySuggestion={handleApplySuggestion}
      />
    </div>
  );
}