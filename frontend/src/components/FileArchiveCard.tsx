import { useEffect, useState } from "react";
import { Archive, FolderOpen } from "lucide-react";
import { TaskService } from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import { Button } from "@/components/Button";
import { SizeText } from "@/components/SizeText";
import { useSettingsStore } from "@/stores/settingsStore";
import { useT } from "@/lib/i18n";
import { Hint } from "@/components/Hint";

interface ArchiveFile {
  path: string;
  name: string;
  sizeBytes: number;
  modTime: string;
}

interface Preview {
  enabled: boolean;
  coldRoot: string;
  minAgeDays: number;
  files: ArchiveFile[];
  note: string;
}

/**
 * 旧文件归档卡：识别长期未访问的文件，压缩到冷目录保留数据。
 * 只读预览 + 显式勾选 + 只压缩不删除原文件。
 */
export function FileArchiveCard() {
  const t = useT();
  const enabled = useSettingsStore((s) => s.settings.fileArchiveEnabled);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [lastPaths, setLastPaths] = useState<string[]>([]);

  const load = () => {
    void TaskService.FileArchivePreview().then((d) => {
      setPreview(d as unknown as Preview);
      setSelected(new Set());
    }).catch(() => setPreview(null));
  };

  useEffect(() => { load(); }, []);

  const run = () => {
    const paths = Array.from(selected);
    if (paths.length === 0) return;
    void TaskService.FileArchive(paths).then((res) => {
      setLastPaths(res.archived ?? []);
      load();
    }).catch(() => setLastPaths([]));
  };

  const toggle = (path: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path); else next.add(path);
      return next;
    });
  };

  const allSelected = preview !== null && preview.files.length > 0 && selected.size === preview.files.length;
  const toggleAll = () => {
    setSelected(allSelected ? new Set() : new Set((preview?.files ?? []).map((f) => f.path)));
  };

  if (!enabled || !preview) return null;

  return (
    <div className="card mb-5 overflow-hidden">
      <div className="flex items-center gap-2 border-b border-border px-4 py-3">
        <Archive size={15} className="text-accent" />
        <span className="text-sm font-medium">{t("旧文件归档")}</span>
        <span className="text-2xs text-text-muted">{t("超过 {n} 天未修改", { n: preview.minAgeDays })}</span>
        {preview.files.length > 0 && (
          <Button variant="ghost" size="sm" className="ml-auto" onClick={toggleAll}>
            {allSelected ? t("取消全选") : t("全选")}
          </Button>
        )}
        <Button variant="primary" size="sm" onClick={run} disabled={selected.size === 0}>
          {t("归档选中 ({n})", { n: selected.size })}
        </Button>
      </div>
      <div className="px-4 py-2 text-2xs text-text-muted">{t(preview.note)}</div>
      {preview.files.length === 0 ? (
        <div className="px-4 py-6 text-center text-xs text-text-muted">{t("未发现符合条件的旧文件")}</div>
      ) : (
        <ul className="max-h-64 overflow-auto">
          {preview.files.map((f) => (
            <li key={f.path} className="flex items-center gap-2 border-b border-border/50 px-4 py-2 text-xs last:border-0">
              <input type="checkbox" checked={selected.has(f.path)} onChange={() => toggle(f.path)} aria-label={f.name} />
              <Hint content={f.path}><span className="min-w-0 flex-1 truncate">{f.name}</span></Hint>
              <SizeText bytes={f.sizeBytes} />
            </li>
          ))}
        </ul>
      )}
      {lastPaths.length > 0 && (
        <div className="border-t border-border bg-surface-2 px-4 py-2 text-2xs text-text-secondary">
          <div className="flex items-center gap-1.5"><FolderOpen size={12} /> {t("已归档 {n} 项，原文件保留", { n: lastPaths.length })}</div>
          <Hint content={preview.coldRoot}><div className="mt-1 truncate text-text-muted">{preview.coldRoot}</div></Hint>
        </div>
      )}
    </div>
  );
}
