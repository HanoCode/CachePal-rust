import { useCallback, useEffect, useMemo, useState } from "react";
import { FileArchive, FolderSearch, FolderOpen, Loader2, RefreshCw, Trash2, Undo2, CalendarDays, HardDrive, FileIcon } from "lucide-react";
import {
  InstallerService,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import { Button } from "@/components/Button";
import { Drawer } from "@/components/Drawer";
import { OperationResultDetails, type OperationResultEntry } from "@/components/OperationResultDetails";
import { SizeText } from "@/components/SizeText";
import { ToolPageShell, toolRowClass, toolStatusClass } from "@/components/ToolPageShell";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";
import { Hint } from "@/components/Hint";

interface CleanItem {
  path: string;
  name: string;
  status: string;
  note?: string;
}

interface FileCleanResultDTO {
  taskId: string;
  deletedCount: number;
  skippedCount: number;
  failedCount: number;
  reclaimed: number;
  undoable: boolean;
  items: CleanItem[];
}

interface InstallerItem {
  name: string;
  path: string;
  size: number;
  modified: string;
  source: string;
  kind: string;
}

interface InstallerResult {
  taskId: string;
  roots: string[];
  items: InstallerItem[];
  totalBytes: number;
  scannedAt: string;
  errors?: string[] | null;
}

/** 安装包清理：只读扫描下载/桌面等位置；删除经回收站，可撤销。 */
export function InstallerView() {
  const t = useT();
  const [result, setResult] = useState<InstallerResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [cleaning, setCleaning] = useState(false);
  const [lastResult, setLastResult] = useState<FileCleanResultDTO | null>(null);
  const [undone, setUndone] = useState(false);
  const [error, setError] = useState("");
  const [selectedItem, setSelectedItem] = useState<InstallerItem | null>(null);

  const load = useCallback(async () => {
    const startedAt = Date.now();
    setLoading(true);
    setError("");
    try {
      const roots: string[] = (await InstallerService.DefaultRoots()) ?? [];
      const dto = (await InstallerService.Scan(roots)) as unknown as InstallerResult;
      setResult(dto);
      setChecked(new Set());
      setLastResult(null);
      setUndone(false);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      // 扫描同步返回很快，保证加载态至少可见 400ms，避免一闪而过。
      const remaining = 400 - (Date.now() - startedAt);
      if (remaining > 0) await new Promise((resolve) => setTimeout(resolve, remaining));
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const addRoot = useCallback(async () => {
    const path = await InstallerService.SelectFolder();
    if (!path || !result) return;
    const dto = (await InstallerService.Scan([...(result.roots ?? []), path])) as unknown as InstallerResult;
    setResult(dto);
    setChecked(new Set());
  }, [result]);

  const runClean = useCallback(async () => {
    if (!result) return;
    setCleaning(true);
    try {
      const out = (await InstallerService.Delete(result.taskId, [...checked])) as unknown as FileCleanResultDTO;
      setLastResult(out);
      setUndone(false);
      setConfirmOpen(false);
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setCleaning(false);
    }
  }, [result, checked, load]);

  const runUndo = useCallback(async () => {
    if (!lastResult) return;
    const ok = await InstallerService.Undo(lastResult.taskId);
    setUndone(ok);
    if (ok) await load();
  }, [lastResult, load]);

  const reveal = useCallback(async (path: string) => {
    try {
      const err = await InstallerService.Reveal(path);
      if (err) setError(err);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  const items = result?.items ?? [];
  const total = items.reduce((n, it) => n + it.size, 0);
  const checkedBytes = useMemo(
    () => items.filter((it) => checked.has(it.path)).reduce((n, it) => n + it.size, 0),
    [items, checked],
  );
  const allSelected = items.length > 0 && items.every((it) => checked.has(it.path));
  const toggleAll = () => {
    setChecked(allSelected ? new Set() : new Set(items.map((it) => it.path)));
  };

  const entries: OperationResultEntry[] = (lastResult?.items ?? []).map((it) => ({
    label: it.name || it.path,
    status: it.status as OperationResultEntry["status"],
    note: it.note,
  }));

  return (
    <>
      <ToolPageShell
        title={t("安装包清理")}
        subtitle={t("扫描下载目录等位置中的安装包，勾选后经系统回收站删除，可撤销。")}
        actions={
          <>
            <Button variant="ghost" icon={FolderSearch} onClick={() => void addRoot()}>{t("添加目录")}</Button>
            <Button variant="secondary" icon={RefreshCw} spinning={loading} onClick={() => void load()}>{t("重新扫描")}</Button>
          </>
        }
        toolbar={
          <>
            <span className="text-xs text-text-secondary">{t("发现 {n} 个安装包", { n: items.length })}</span>
            <span className="text-xs text-text-muted">·</span>
            <SizeText bytes={total} />
            <span className="ml-auto flex items-center gap-2">
              <span className="text-xs text-text-secondary">{t("已选 {n} 项", { n: checked.size })}</span>
              <SizeText bytes={checkedBytes} />
              <Button variant="primary" size="sm" icon={Trash2} disabled={checked.size === 0} onClick={() => setConfirmOpen(true)}>
                {t("清理选中")}
              </Button>
            </span>
          </>
        }
        footer={
          <>
            <div className="text-xs text-text-muted">
              {lastResult
                ? undone
                  ? t("已撤销，文件已从回收站还原")
                  : t("已移入回收站 {n} 项 · {s}", { n: lastResult.deletedCount, s: formatBytes(lastResult.reclaimed) })
                : t("安装包删除后如需重装需重新下载；全部经回收站，可撤销。")}
            </div>
            <div className="flex items-center gap-2">
              <Button variant="ghost" size="sm" disabled={items.length === 0} onClick={toggleAll}>
                {allSelected ? t("取消全选") : t("全选")}
              </Button>
              {lastResult?.undoable && !undone && (
                <Button variant="secondary" icon={Undo2} onClick={() => void runUndo()}>{t("撤销上次清理")}</Button>
              )}
            </div>
          </>
        }
      >
        {error && <div className="px-5 py-3 text-sm text-destructive">{error}</div>}
        {loading && items.length === 0 ? (
          <div className="flex items-center gap-2 px-5 py-16 text-sm text-text-muted">
            <Loader2 size={16} className="animate-spin" />{t("正在扫描安装包…")}
          </div>
        ) : items.length === 0 ? (
          <div className="px-5 py-16 text-center text-sm text-text-muted">
            <FileArchive size={24} className="mx-auto mb-3" />
            {t("未发现可清理的安装包")}
            <p className="mt-2 text-xs">{t("Windows 仅列出 14 天以上未变动的 MSI；macOS 列出 DMG / PKG / ISO / XIP 等。")}</p>
          </div>
        ) : (
          items.map((it) => (
            <div key={it.path} className={`${toolRowClass} cursor-pointer`} onClick={() => setSelectedItem(it)}>
              <input
                type="checkbox"
                className="mt-1 size-4 shrink-0"
                checked={checked.has(it.path)}
                aria-label={it.name}
                onClick={(e) => e.stopPropagation()}
                onChange={(e) => {
                  setChecked((prev) => {
                    const next = new Set(prev);
                    if (e.target.checked) next.add(it.path);
                    else next.delete(it.path);
                    return next;
                  });
                }}
              />
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <Hint content={t("查看详情")}>
                    <button type="button" className="focus-ring interactive truncate text-sm font-medium hover:text-accent">
                      {it.name}
                    </button>
                  </Hint>
                </div>
                <Hint content={it.path}><div className="truncate text-xs text-text-muted">{it.path}</div></Hint>
              </div>
              <span className={toolStatusClass(true)}>{it.source} · {it.kind.toUpperCase()}</span>
              <SizeText bytes={it.size} />
              <Hint content={t("打开所在目录")}>
                <button
                  type="button"
                  aria-label={t("打开所在目录")}
                  onClick={(e) => { e.stopPropagation(); void reveal(it.path); }}
                  className="focus-ring interactive shrink-0 rounded-lg p-2 text-text-muted hover:bg-surface-2 hover:text-text"
                >
                  <FolderOpen size={14} />
                </button>
              </Hint>
            </div>
          ))
        )}
      </ToolPageShell>

      <Drawer open={confirmOpen} onClose={() => setConfirmOpen(false)} title={t("确认清理安装包")}>
        <div className="space-y-4 px-5 py-4">
          <p className="text-sm text-text-secondary">
            {t("选中的 {n} 个安装包将移入系统回收站，可随时还原。", { n: checked.size })}
          </p>
          <div className="rounded-lg bg-surface-2 px-3 py-2 text-sm">
            <SizeText bytes={checkedBytes} />
          </div>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setConfirmOpen(false)}>{t("取消")}</Button>
            <Button variant="danger" icon={cleaning ? Loader2 : Trash2} spinning={cleaning} disabled={cleaning} onClick={() => void runClean()}>
              {t("确认清理")}
            </Button>
          </div>
        </div>
      </Drawer>

      <Drawer open={lastResult !== null} onClose={() => setLastResult(null)} title={t("清理结果")}>
        <div className="px-5 py-4">
          <OperationResultDetails entries={entries} />
        </div>
      </Drawer>

      {/* 安装包详情抽屉 */}
      <Drawer open={selectedItem !== null} onClose={() => setSelectedItem(null)} title={t("安装包详情")}>
        {selectedItem && (
          <div className="px-5 py-4">
            <div className="space-y-4">
              <div className="flex items-start gap-3">
                <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-lg bg-surface-2">
                  <FileIcon size={24} className="text-text-muted" />
                </div>
                <div className="min-w-0 flex-1">
                  <h3 className="text-sm font-medium text-text">{selectedItem.name}</h3>
                  <p className="mt-1 text-xs text-text-muted break-all">{selectedItem.path}</p>
                </div>
              </div>

              <div className="grid grid-cols-2 gap-3 rounded-lg border border-border p-3 text-xs">
                <div className="space-y-1">
                  <div className="flex items-center gap-1 text-text-muted">
                    <HardDrive size={12} />
                    <span>大小</span>
                  </div>
                  <div className="font-medium">{formatBytes(selectedItem.size)}</div>
                </div>
                <div className="space-y-1">
                  <div className="flex items-center gap-1 text-text-muted">
                    <CalendarDays size={12} />
                    <span>修改时间</span>
                  </div>
                  <div className="font-medium">{selectedItem.modified}</div>
                </div>
                <div className="space-y-1">
                  <div className="text-text-muted">来源</div>
                  <div className="font-medium">{selectedItem.source}</div>
                </div>
                <div className="space-y-1">
                  <div className="text-text-muted">类型</div>
                  <div className="font-medium">{selectedItem.kind.toUpperCase()}</div>
                </div>
              </div>

              <div className="text-xs text-text-secondary">
                <p className="leading-relaxed">
                  {selectedItem.kind.toLowerCase() === 'dmg' && '此文件为 macOS 磁盘映像，包含可安装的应用程序。'}
                  {selectedItem.kind.toLowerCase() === 'pkg' && '此文件为 macOS 安装包，双击后可运行安装向导。'}
                  {selectedItem.kind.toLowerCase() === 'msi' && '此文件为 Windows 安装程序包，通常由系统自动处理。'}
                  {selectedItem.kind.toLowerCase() === 'exe' && '此文件为 Windows 可执行安装程序。'}
                  {selectedItem.kind.toLowerCase() === 'iso' && '此文件为光盘映像文件，可挂载或刻录到光盘。'}
                  {selectedItem.kind.toLowerCase() === 'xip' && '此文件为 macOS 压缩归档，由苹果官方分发。'}
                  {' 删除后将移动到系统回收站，可以随时还原。'}
                </p>
              </div>

              <div className="flex justify-end gap-2 border-t border-border pt-4">
                <Button variant="ghost" size="sm" onClick={() => setSelectedItem(null)}>
                  {t("关闭")}
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  icon={FolderOpen}
                  onClick={() => void reveal(selectedItem.path)}
                >
                  {t("打开所在目录")}
                </Button>
              </div>
            </div>
          </div>
        )}
      </Drawer>
    </>
  );
}
