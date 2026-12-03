import type { ReactNode } from "react";
import { ResultWorkspace } from "@/components/ResultWorkspace";

/**
 * Unified frame for the main content region. The app shell owns the titlebar
 * and sidebar; this component owns only content geometry: a constant header
 * rhythm, one stable scroll stage, and optional named regions. Every view
 * state (empty / scanning / result / error) renders inside the SAME frame, so
 * switching states never moves the content or its scroll position.
 *
 * Region slots are forwarded to ResultWorkspace; pages adopt them gradually
 * instead of each inventing its own header/toolbar/footer spacing.
 */
export function PageShell({
  children,
  title,
  subtitle,
  actions,
  summary,
  toolbar,
  notice,
  footer,
  overlay,
  contentWidth = "fluid",
  className = "",
}: {
  children: ReactNode;
  title?: string;
  subtitle?: string;
  actions?: ReactNode;
  summary?: ReactNode;
  toolbar?: ReactNode;
  notice?: ReactNode;
  footer?: ReactNode;
  overlay?: ReactNode;
  contentWidth?: "fluid" | "readable" | "wide";
  className?: string;
}) {
  return (
    <main className={`page-shell relative ${className}`} data-content-width={contentWidth}>
      {(title || actions) && (
        <header className="page-shell-header">
          <div className="page-shell-heading">
            {title && <h1 className="page-shell-title">{title}</h1>}
            {subtitle && <p className="page-shell-subtitle">{subtitle}</p>}
          </div>
          {actions && <div className="page-shell-actions">{actions}</div>}
        </header>
      )}

      <div className="page-shell-stage">
        <ResultWorkspace
          className="page-shell-content"
          summary={summary}
          toolbar={toolbar}
          notice={notice}
        >
          {children}
        </ResultWorkspace>
        {overlay}
      </div>

      {footer && <footer className="page-shell-footer">{footer}</footer>}
    </main>
  );
}
