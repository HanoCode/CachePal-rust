import { useEffect, useState } from "react";
import { HardDrive } from "lucide-react";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { fetchDiskVolumes, type DiskVolume } from "@/services/api";
import { formatBytes } from "@/lib/format";
import { Hint } from "@/components/Hint";

/** 选择磁盘：卷列表来自真实挂载点；系统盘始终参与，其他盘可选。 */
export function VolumeScanDialog({
  open,
  onClose,
  onConfirm,
  t,
}: {
  open: boolean;
  onClose: () => void;
  onConfirm: (roots: string[]) => void;
  t: (key: string, params?: Record<string, string | number>) => string;
}) {
  const [volumes, setVolumes] = useState<DiskVolume[]>([]);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [loading, setLoading] = useState(false);
  const [denied, setDenied] = useState(false);

  useEffect(() => {
    if (!open) return;
    let active = true;
    setLoading(true);
    void fetchDiskVolumes()
      .then((dto) => {
        if (!active) return;
        setDenied(dto.denied);
        setVolumes(dto.volumes.filter((v) => !v.mountPoint.startsWith("/System/") && !v.mountPoint.startsWith("/dev")));
      })
      .catch(() => {
        if (active) setVolumes([]);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [open]);

  const system = volumes.find((v) => v.mountPoint === "/" || /^[A-Za-z]:[\\/]?$/.test(v.mountPoint));
  const others = volumes.filter((v) => v !== system);

  const toggle = (mount: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(mount)) next.delete(mount);
      else next.add(mount);
      return next;
    });
  };

  const confirm = () => {
    const roots = [...new Set([...(system ? [system.mountPoint] : []), ...selected])];
    onConfirm(roots);
  };

  return (
    <Modal open={open} onClose={onClose} label={t("选择要扫描的磁盘")} width={520}>
      <h2 className="text-lg font-semibold text-text">{t("选择要扫描的磁盘")}</h2>
      <p className="mt-1 text-xs text-text-secondary">{t("系统盘始终扫描；选择其他磁盘可查找更多开发文件")}</p>

      <div className="mt-4 space-y-1.5">
        {system && (
          <div className="flex items-center gap-3 rounded-lg border border-border bg-surface-2 px-3 py-2.5">
            <HardDrive size={16} className="shrink-0 text-accent" />
            <span className="min-w-0 flex-1 truncate text-sm text-text">{t("系统盘 · 始终扫描")}</span>
            <span className="tabular text-2xs text-text-muted">
              {t("可用 {size}", { size: formatBytes(system.availableBytes) })}
            </span>
          </div>
        )}
        {others.map((v) => {
          const checked = selected.has(v.mountPoint);
          return (
            <button
              key={v.mountPoint}
              type="button"
              onClick={() => toggle(v.mountPoint)}
              aria-pressed={checked}
              className="focus-ring interactive flex w-full items-center gap-3 rounded-lg border border-border px-3 py-2.5 text-left hover:bg-surface-2"
            >
              <span
                className={`flex h-4 w-4 shrink-0 items-center justify-center rounded border ${checked ? "border-accent bg-accent text-white" : "border-border-strong bg-surface"}`}
              >
                {checked && <span className="text-2xs leading-none">✓</span>}
              </span>
              <HardDrive size={16} className="shrink-0 text-text-muted" />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm text-text">{v.name}</span>
                <Hint content={v.mountPoint}><span className="block truncate font-mono text-2xs text-text-muted">{v.mountPoint}</span></Hint>
              </span>
              <span className="tabular shrink-0 text-2xs text-text-muted">
                {t("可用 {size}", { size: formatBytes(v.availableBytes) })}
              </span>
            </button>
          );
        })}
        {!loading && volumes.length === 0 && (
          <p className="rounded-lg border border-dashed border-border px-3 py-6 text-center text-xs text-text-muted">
            {denied ? t("磁盘空间分析未启用") : t("未发现可用磁盘")}
          </p>
        )}
      </div>

      <div className="mt-5 flex items-center justify-between gap-3">
        <span className="text-xs text-text-secondary">
          {selected.size > 0 ? t("已选择 {count} 个磁盘", { count: selected.size }) : t("仅扫描系统盘")}
        </span>
        <div className="flex gap-2">
          <Button onClick={onClose}>{t("取消")}</Button>
          <Button variant="primary" onClick={confirm} disabled={loading || volumes.length === 0}>
            {t("开始扫描")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
