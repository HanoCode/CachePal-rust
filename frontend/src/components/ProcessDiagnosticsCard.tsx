import { useCallback, useEffect, useState } from "react";
import { Activity, RefreshCw } from "lucide-react";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { fetchProcessDiagnostics, terminatePortProcess } from "@/services/api";
import { showToast } from "@/stores/toastStore";

interface Zombie {
  pid: number;
  ppid: number;
  name: string;
  parentName: string;
  note: string;
}

interface PortOwner {
  port: number;
  pid: number;
  name: string;
  address: string;
}

interface Diagnostics {
  zombies: Zombie[] | null;
  ports: PortOwner[] | null;
  errors: string[] | null;
  checkedAt: string;
}

/**
 * 进程与端口诊断：僵尸进程只读展示（已退出，无法 kill）；
 * 端口占用进程必须经二次确认才发送终止信号，前端不提供静默终止入口。
 */
export function ProcessDiagnosticsCard() {
  const [data, setData] = useState<Diagnostics | null>(null);
  const [target, setTarget] = useState<PortOwner | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      setData((await fetchProcessDiagnostics()) as Diagnostics);
    } catch {
      /* 诊断失败不阻断仪表盘 */
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  if (!data) return null;

  const zombies = data.zombies ?? [];
  const ports = data.ports ?? [];
  const errors = data.errors ?? [];

  const terminate = async () => {
    if (!target) return;
    setBusy(true);
    try {
      const r = await terminatePortProcess(target.pid, target.port, true);
      showToast(r.message || "终止失败", r.ok ? "success" : "error");
      if (r.ok) setTarget(null);
      await load();
    } catch (e) {
      showToast(`终止失败：${String(e)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="card p-4">
      <div className="flex items-center gap-2">
        <Activity size={15} className="text-accent" />
        <span className="text-sm font-medium">进程与端口</span>
        <span className="text-2xs text-text-muted">僵尸进程只读；端口进程需确认后终止</span>
        <div className="ml-auto">
          <Button variant="ghost" size="sm" icon={RefreshCw} onClick={() => void load()} disabled={busy}>
            刷新
          </Button>
        </div>
      </div>

      {zombies.length === 0 && ports.length === 0 && errors.length === 0 && (
        <p className="mt-3 text-xs text-text-muted">未发现僵尸进程或开发端口占用。</p>
      )}

      {zombies.length > 0 && (
        <div className="mt-3 space-y-1">
          <div className="text-2xs text-text-muted">僵尸进程（只能由父进程回收）</div>
          {zombies.map((z) => (
            <div key={z.pid} className="flex flex-wrap items-center gap-x-2 text-xs">
              <span className="font-mono">PID {z.pid}</span>
              <span className="text-text-secondary">
                {z.name} ← 父进程 {z.parentName}（PPID {z.ppid}）
              </span>
              <span className="text-text-muted">{z.note}</span>
            </div>
          ))}
        </div>
      )}

      {ports.length > 0 && (
        <div className="mt-3 space-y-1">
          <div className="text-2xs text-text-muted">开发端口占用（3000 / 5173 / 8000）</div>
          {ports.map((p) => (
            <div key={`${p.port}-${p.pid}`} className="flex flex-wrap items-center gap-x-2 text-xs">
              <span className="font-mono">:{p.port}</span>
              <span className="text-text-secondary">
                {p.name || "未知进程"} · PID {p.pid} · {p.address}
              </span>
              <Button
                variant="danger"
                size="sm"
                className="ml-auto"
                onClick={() => setTarget(p)}
              >
                终止进程
              </Button>
            </div>
          ))}
        </div>
      )}

      {errors.length > 0 && <p className="mt-2 text-2xs text-text-muted">{errors.join("；")}</p>}

      <Modal open={target !== null} onClose={() => setTarget(null)} label="终止进程确认" width={440}>
        <h2 className="text-lg font-semibold">确认终止进程？</h2>
        <p className="mt-3 text-sm text-text-secondary">
          将向 PID {target?.pid}（{target?.name || "未知进程"}）发送终止信号，该进程正监听端口 :{target?.port}。
        </p>
        <p className="mt-2 text-xs text-text-muted">
          此操作不可撤销，未保存的工作可能丢失。AI agent 进程、系统进程与应用自身已被后端拒绝。
        </p>
        <div className="mt-5 flex justify-end gap-2">
          <Button variant="secondary" onClick={() => setTarget(null)} disabled={busy}>
            取消
          </Button>
          <Button variant="danger" onClick={() => void terminate()} disabled={busy}>
            {busy ? "终止中…" : "确认终止"}
          </Button>
        </div>
      </Modal>
    </div>
  );
}
