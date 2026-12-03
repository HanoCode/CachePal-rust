import { t } from "@/lib/i18n";
import type { ReactNode } from "react";
import { Button } from "@/components/Button";
import { useUpdateStore } from "@/stores/updateStore";
import { openExternal } from "@/lib/links";

/** 行内只处理 `代码` 与 **加粗**，其余文本由 React 转义，不解析 HTML。 */
function inline(text: string): ReactNode[] {
  return text
    .split(/(`[^`]+`|\*\*[^*]+\*\*)/)
    .filter((p) => p !== "")
    .map((part, i) => {
      if (part.startsWith("`")) {
        return (
          <code key={i} className="rounded bg-surface-2 px-1 font-mono text-2xs">
            {part.slice(1, -1)}
          </code>
        );
      }
      if (part.startsWith("**")) {
        return (
          <strong key={i} className="font-medium text-text">
            {part.slice(2, -2)}
          </strong>
        );
      }
      return <span key={i}>{part}</span>;
    });
}

/** 更新说明：只渲染标题、列表与段落的 Markdown 子集。 */
function Notes({ md }: { md: string }) {
  const blocks: ReactNode[] = [];
  let items: string[] = [];
  const flush = () => {
    if (items.length === 0) return;
    const list = items;
    items = [];
    blocks.push(
      <ul key={`ul-${blocks.length}`} className="list-disc space-y-1 pl-5">
        {list.map((t, i) => (
          <li key={i}>{inline(t)}</li>
        ))}
      </ul>,
    );
  };
  for (const raw of md.split("\n")) {
    const line = raw.trim();
    const bullet = line.match(/^[-*]\s+(.*)$/);
    if (bullet) {
      items.push(bullet[1]);
      continue;
    }
    flush();
    const heading = line.match(/^#{1,6}\s+(.*)$/);
    if (heading) {
      blocks.push(
        <div key={`h-${blocks.length}`} className="pt-2 font-medium text-text">
          {inline(heading[1])}
        </div>,
      );
    } else if (line !== "") {
      blocks.push(<p key={`p-${blocks.length}`}>{inline(line)}</p>);
    }
  }
  flush();
  return <div className="space-y-1.5 text-sm text-text-secondary">{blocks}</div>;
}

/** 检查更新弹窗：按更新状态显示检查中、已是最新、发现新版本、下载进度、可重启更新或错误。 */
export function UpdateDialog() {
  const { status, dialogOpen, applyError, closeDialog, check, download, apply } = useUpdateStore();
  if (!dialogOpen) return null;

  const state = status?.state ?? "idle";
  const current = status?.current ?? "";
  const latest = status?.latest ?? "";
  const pct =
    status && status.total > 0 ? Math.min(100, Math.round((status.done / status.total) * 100)) : 0;

  let title = t("检查更新");
  let body: ReactNode = null;
  let actions: ReactNode = null;

  switch (state) {
    case "idle":
    case "checking":
      body = <p className="text-sm text-text-secondary">{t("正在检查更新…")}</p>;
      break;
    case "latest":
      title = t("已是最新版本");
      body = <p className="text-sm text-text-secondary">{t("当前版本 {v}，没有可用更新。", { v: current })}</p>;
      break;
    case "found":
      title = t("发现新版本 {v}", { v: latest });
      body = (
        <>
          <p className="mb-2 text-sm text-text-secondary">{t("当前版本 {v}", { v: current })}</p>
          {status?.notes ? <Notes md={status.notes} /> : null}
        </>
      );
      actions = status?.canSelfUpdate ? (
        <Button variant="primary" onClick={() => void download()}>
          {t("下载更新")}
        </Button>
      ) : (
        <Button variant="primary" onClick={() => openExternal(status?.releaseUrl ?? "")}>
          {t("前往下载页")}
        </Button>
      );
      break;
    case "downloading":
      title = t("正在下载 {v}", { v: latest });
      body = (
        <div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-surface-2">
            <div className="h-full bg-accent transition-[width] duration-300" style={{ width: `${pct}%` }} />
          </div>
          <p className="tabular mt-2 text-xs text-text-muted">{pct}%</p>
        </div>
      );
      break;
    case "ready":
      title = t("新版本 {v} 已下载", { v: latest });
      body = <p className="text-sm text-text-secondary">{t("重启 CachePal 即可完成更新。")}</p>;
      actions = (
        <Button variant="primary" onClick={() => void apply()}>
          {t("立即重启更新")}
        </Button>
      );
      break;
    case "error":
      title = t("检查更新失败");
      body = <p className="break-all text-sm text-destructive">{status?.error}</p>;
      actions = (
        <Button variant="secondary" onClick={() => void check()}>
          {t("重试")}
        </Button>
      );
      break;
    case "dev":
      title = t("开发版本");
      body = (
        <p className="text-sm text-text-secondary">{t("开发构建不参与在线更新，只有正式发布的版本才会自动更新。")}</p>
      );
      break;
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/30" onClick={closeDialog}>
      <div
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className="dialog-surface card w-[440px] max-w-[90vw] rounded-xl p-5"
        onClick={(e) => e.stopPropagation()}
      >
        <h2 className="mb-3 text-lg font-semibold">{title}</h2>
        {body}
        {applyError && <p className="mt-3 break-all text-xs text-destructive">{applyError}</p>}
        <div className="mt-5 flex justify-end gap-2">
          <Button variant="secondary" onClick={closeDialog}>
            {t("关闭")}
          </Button>
          {actions}
        </div>
      </div>
    </div>
  );
}
