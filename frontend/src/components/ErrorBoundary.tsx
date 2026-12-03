import { Component, type ErrorInfo, type ReactNode } from "react";
import { t } from "@/lib/i18n";
import { copyText } from "@/lib/clipboard";

/**
 * 顶层错误边界：任何视图渲染异常都只影响当前界面，不再整窗白屏。
 *
 * 为什么必须有：桌面应用没有浏览器地址栏可以刷新，渲染抛错后用户只能强退。
 * 这里保留错误详情、提供重试与重新加载两条恢复路径，并明确告知扫描/清理数据
 * 不受影响（错误只发生在渲染层）。
 */
export class ErrorBoundary extends Component<
  { children: ReactNode },
  { error: Error | null; copied: boolean }
> {
  state = { error: null as Error | null, copied: false };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    // 保留控制台堆栈，方便用户反馈时直接复制；不写入磁盘，避免产生额外文件。
    console.error("[CachePal] 界面渲染异常", error, info.componentStack);
  }

  private reset = () => {
    this.setState({ error: null, copied: false });
  };

  private reload = () => {
    window.location.reload();
  };

  private copy = async () => {
    const { error } = this.state;
    const text = [error?.message ?? "unknown error", error?.stack ?? ""].join("\n\n");
    const ok = await copyText(text);
    if (ok) {
      this.setState({ copied: true });
      window.setTimeout(() => this.setState({ copied: false }), 1600);
    } else {
      // 剪贴板不可用时保持原文可见，用户可手动选择复制。
    }
  };

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;

    return (
      <div className="flex h-full min-h-screen items-center justify-center bg-bg p-6">
        <div className="card w-full max-w-lg rounded-xl border border-border bg-surface p-6">
          <h1 className="text-lg font-semibold">{t("界面出现异常")}</h1>
          <p className="mt-2 text-sm text-text-secondary">
            {t("已捕获错误，扫描与清理结果不受影响。可以重试渲染，或重新加载应用。")}
          </p>

          <pre className="scroll-fade mt-4 max-h-40 overflow-auto rounded-lg border border-border bg-surface-2 p-3 font-mono text-2xs text-text-secondary">
            {error.message || String(error)}
          </pre>

          <div className="mt-5 flex flex-wrap justify-end gap-2">
            <button
              type="button"
              onClick={() => void this.copy()}
              className="focus-ring interactive h-8 rounded-lg border border-border px-3 text-sm text-text-secondary hover:bg-surface-2"
            >
              {this.state.copied ? t("已复制") : t("复制错误信息")}
            </button>
            <button
              type="button"
              onClick={this.reset}
              className="focus-ring interactive h-8 rounded-lg border border-border px-3 text-sm text-text-secondary hover:bg-surface-2"
            >
              {t("重试渲染")}
            </button>
            <button
              type="button"
              onClick={this.reload}
              className="focus-ring interactive h-8 rounded-lg bg-accent px-3 text-sm font-medium text-white hover:bg-accent-hover"
            >
              {t("重新加载")}
            </button>
          </div>
        </div>
      </div>
    );
  }
}

export default ErrorBoundary;
