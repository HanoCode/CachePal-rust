import type { ReactNode } from "react";

/**
 * Shared result frame: summary / toolbar / notice / body. Only the body is
 * required, so empty, scanning, result, and error states can all use the same
 * container with identical geometry. Regions are optional so callers adopt
 * them without a layout rewrite.
 */
export function ResultWorkspace({
  summary,
  toolbar,
  notice,
  children,
  className = "",
}: {
  summary?: ReactNode;
  toolbar?: ReactNode;
  notice?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={`result-workspace ${className}`}>
      {summary && <div className="result-workspace-summary">{summary}</div>}
      {toolbar && <header className="result-workspace-toolbar">{toolbar}</header>}
      {notice && <div className="result-workspace-notice">{notice}</div>}
      <div className="result-workspace-body">{children}</div>
    </section>
  );
}
