import { useEffect, useState } from "react";
import { RotateCcw } from "lucide-react";
import { Button } from "@/components/Button";
import { fetchPendingCleans, recoverPendingCleans } from "@/services/api";
import { showToast } from "@/stores/toastStore";

interface PendingClean {
  taskId: string;
  startedAt: string;
  movedCount: number;
  uncertainCount: number;
  totalCount: number;
}

/**
 * 崩溃恢复提示：仅当存在上次中断、未确认的清理时显示。
 * 恢复只撤销已移入回收站的项（复用与手动撤销相同的后端通道）；
 * 崩溃窗口内无法确认的项只提示用户自行核对，不做任何自动删除。
 */
export function RecoveryNotice() {
  const [pending, setPending] = useState<PendingClean[]>([]);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let alive = true;
    void fetchPendingCleans()
      .then((list) => {
        if (alive) setPending(list);
      })
      .catch(() => {
        /* 探测失败不阻断 UI */
      });
    return () => {
      alive = false;
    };
  }, []);

  if (pending.length === 0) return null;
  const moved = pending.reduce((n, p) => n + p.movedCount, 0);
  const uncertain = pending.reduce((n, p) => n + p.uncertainCount, 0);

  const recover = async () => {
    setBusy(true);
    try {
      const r = await recoverPendingCleans();
      setPending([]);
      const parts = [`已恢复 ${r.restored} 项`];
      if (r.missing > 0) parts.push(`回收站中已不存在 ${r.missing} 项`);
      if (r.failed > 0) parts.push(`恢复失败 ${r.failed} 项`);
      if (r.uncertainCount > 0) parts.push(`另有 ${r.uncertainCount} 项需自行核对回收站`);
      showToast(parts.join("，"), r.failed > 0 ? "error" : "success");
    } catch (e) {
      showToast(`恢复失败：${String(e)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="mx-5 mt-3 rounded-lg border border-accent/30 bg-accent-soft px-3 py-2 text-xs">
      <div className="flex flex-wrap items-center gap-2">
        <RotateCcw size={14} className="shrink-0 text-accent" />
        <span className="text-text">
          上次有清理未完成：{pending.length} 次，{moved} 项已移入回收站
          {uncertain > 0 ? `，${uncertain} 项状态未确认` : ""}。
        </span>
        <Button variant="secondary" disabled={busy} onClick={() => void recover()}>
          {busy ? "恢复中…" : "撤销已移动项"}
        </Button>
      </div>
      <p className="mt-1 pl-6 text-text-muted">
        恢复只把已移动项从回收站放回原位；未确认的项请自行核对回收站。不会重新删除任何文件。
      </p>
    </div>
  );
}
