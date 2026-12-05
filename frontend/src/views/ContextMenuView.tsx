import { useCallback, useEffect, useMemo, useState } from "react";
import { FolderOpen, MousePointerClick, RefreshCw, ShieldAlert, Trash2, X } from "lucide-react";
import { Button } from "@/components/Button";
import { Drawer } from "@/components/Drawer";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { AnalysisIntro } from "@/components/FileScanIntro";
import { EmptyState } from "@/components/EmptyState";
import { ToolPageShell, toolRowClass, toolTabClass } from "@/components/ToolPageShell";
import { ScanState } from "@/components/ScanState";
import { BrandMark } from "@/components/BrandMark";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import {
  cancelContextMenuScan,
  deleteContextMenuEntries,
  openContextMenuBackupDir,
  scanContextMenus,
  type ContextMenuEntry,
} from "@/services/api";

/**
 * 右键菜单清理页（系统维护模块，仅 Windows；参考 temp/light-c ContextMenuModule）。
 * 扫描注册表中指向不存在程序的右键菜单残留；三态判定，只默认勾选失效项；
 * 删除前逐键 reg.exe export 备份，备份失败整批拒绝。
 */
export function ContextMenuView() {
  const settings = useSettingsStore((s) => s.settings);
  const tt = useT();
  const showToast = useToastStore((s) => s.show);

  const enabled = settings.sysmaintContextMenu === true;
  const [scan, setScan] = useState<Awaited<ReturnType<typeof scanContextMenus>> | null>(null);
  const [loading, setLoading] = useState(false);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [invalidOnly, setInvalidOnly] = useState(false);
  const [detail, setDetail] = useState<ContextMenuEntry | null>(null);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [deleting, setDeleting] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await scanContextMenus();
      if (res.cancelled) {
        showToast(tt("扫描已取消"), "info");
        return;
      }
      setScan(res);
      // 默认只勾选「确实失效且非系统保护」的条目。
      setSelected(new Set(
        (res.entries ?? [])
          .filter((e) => e.exeStatus === "missing" && !e.isSystemProtected)
          .map((e) => e.id),
      ));
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setLoading(false);
    }
  }, [showToast, tt]);

  useEffect(() => {
    if (enabled) void load();
  }, [enabled, load]);

  const entries = scan?.entries ?? [];
  const visible = useMemo(
    () => (invalidOnly ? entries.filter((e) => e.exeStatus === "missing") : entries),
    [entries, invalidOnly],
  );
  const selectedEntries = entries.filter((e) => selected.has(e.id));
  const invalidCount = entries.filter((e) => e.exeStatus === "missing").length;
  const selectableVisible = visible.filter((e) => !e.isSystemProtected);
  const allVisibleSelected = selectableVisible.length > 0 && selectableVisible.every((e) => selected.has(e.id));

  const toggle = useCallback((id: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const toggleAll = useCallback(() => {
    setSelected((prev) => {
      const next = new Set(prev);
      for (const e of selectableVisible) {
        if (allVisibleSelected) next.delete(e.id);
        else next.add(e.id);
      }
      return next;
    });
  }, [selectableVisible, allVisibleSelected]);

  const runDelete = useCallback(async () => {
    if (selectedEntries.length === 0) return;
    setDeleting(true);
    try {
      const res = await deleteContextMenuEntries(
        selectedEntries.map((e) => ({ id: e.id, regRoot: e.regRoot, regSubpath: e.regSubpath })),
      );
      setConfirmOpen(false);
      if (res.failedCount > 0) {
        showToast(tt("已清理 {n} 项，{f} 项失败", { n: res.deletedCount, f: res.failedCount }), "error");
      } else {
        showToast(tt("已清理 {n} 项右键菜单残留", { n: res.deletedCount }), "success");
      }
      void load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setDeleting(false);
    }
  }, [selectedEntries, load, showToast, tt]);

  const openBackup = useCallback(async () => {
    const err = await openContextMenuBackupDir();
    if (err) showToast(err, "error");
  }, [showToast]);

  if (!enabled) {
    return (
      <EmptyState
        icon={MousePointerClick}
        title={tt("右键菜单清理未开启")}
        description={tt("开启后，这里会扫描 Windows 注册表中指向已卸载软件的失效右键菜单项。删除前自动备份，备份失败不会删除任何键。")}
        actionLabel={tt("启用右键菜单清理")}
        onAction={() => useSettingsStore.getState().update("sysmaintContextMenu", true)}
      />
    );
  }

  return (
    <>
      <ToolPageShell
        title={tt("右键菜单清理")}
        subtitle={loading ? <ScanState tone="inline" title={tt("正在扫描…")} /> : tt("{n} 条菜单项 · {bad} 条失效", { n: entries.length, bad: invalidCount })}
        actions={<>
          {loading && (
            <div className="flex items-center gap-1.5 text-xs text-text-muted" aria-hidden="true">
              <BrandMark variant="sweep" size={14} />
              <span className="loading-dot">.</span><span className="loading-dot">.</span><span className="loading-dot">.</span>
            </div>
          )}
          {loading && (
            <Button variant="secondary" icon={X} size="sm" onClick={() => void cancelContextMenuScan()}>{tt("取消扫描")}</Button>
          )}
          {(loading || entries.length > 0) && (
            <Button variant="primary" icon={RefreshCw} size="sm" spinning={loading} disabled={loading} onClick={() => void load()}>{tt("重新扫描")}</Button>
          )}
        </>}
        toolbar={<>
          <button type="button" onClick={() => setInvalidOnly((v) => !v)} className={toolTabClass(invalidOnly)}>
            {tt("只看失效项")}
          </button>
          <button type="button" onClick={openBackup} className={toolTabClass(false)}>
            <FolderOpen size={14} />{tt("打开备份目录")}
          </button>
        </>}
        footer={<>
          <span className="text-xs text-text-muted">{tt("已选")} {selected.size} / {visible.length} {tt("条")}</span>
          <div className="flex items-center gap-2">
            <Button variant="ghost" size="sm" disabled={selectableVisible.length === 0} onClick={toggleAll}>
              {allVisibleSelected ? tt("取消全选") : tt("全选")}
            </Button>
            <Button variant="primary" icon={Trash2} disabled={selected.size === 0 || deleting} onClick={() => setConfirmOpen(true)}>
              {tt("清理（{n}）", { n: selected.size })}
            </Button>
          </div>
        </>}
      >
        {loading && <ScanState title={tt("正在扫描右键菜单")} description={tt("只读检查注册表，不修改任何条目")} rows={6} />}
        {!loading && visible.length > 0 && (
          <AIAnalysisCard
            mode="items"
            domain="context-menu"
            items={visible.map((e) => ({
              id: e.id,
              name: e.displayName,
              category: e.scope || "context-menu",
              risk: e.exeStatus === "missing" ? "elevated" : "confirm",
              selectable: !e.isSystemProtected,
              note: e.exeStatus === "missing" ? tt("目标程序已不存在") : undefined,
            }))}
            compact
            onAdvice={(advice) => {
              if (advice.action === "show_details" || advice.action === "navigate_to") {
                const entry = entries.find((e) => e.id === advice.target);
                if (entry) setDetail(entry);
              } else if (advice.action === "run_scan") {
                void load();
              }
            }}
          />
        )}
        {!loading && visible.map((e) => (
          <div key={e.id} className={toolRowClass}>
            <input
              type="checkbox"
              checked={selected.has(e.id)}
              disabled={e.isSystemProtected}
              onChange={() => toggle(e.id)}
              className="shrink-0"
              aria-label={e.displayName}
            />
            <button type="button" onClick={() => setDetail(e)} className="min-w-0 flex-1 text-left">
              <span className="block truncate font-medium">{e.displayName}</span>
              <span className="mt-1 block truncate text-xs text-text-muted">
                {e.exeStatus === "missing" ? tt("目标程序已不存在") : e.exeStatus === "unknown" ? tt("无法判定目标程序") : tt("目标程序正常")}
                {" · "}{tt("作用范围：{scope}", { scope: e.scope })}
              </span>
              <code className="mt-0.5 block truncate font-mono text-2xs text-text-secondary">{e.registryPath}</code>
            </button>
            {e.isSystemProtected && (
              <span className="shrink-0 inline-flex items-center gap-1 text-xs text-text-muted">
                <ShieldAlert size={14} />{tt("系统保护")}
              </span>
            )}
            {e.needsAdmin && !e.isSystemProtected && (
              <span className="shrink-0 text-2xs text-redownload">{tt("需管理员")}</span>
            )}
          </div>
        ))}
        {!loading && visible.length === 0 && (
          <AnalysisIntro
            kind="registry"
            title={invalidOnly ? tt("未发现失效的右键菜单项") : tt("未发现右键菜单项")}
            description={tt("当前扫描位置下没有需要清理的右键菜单残留。可重新扫描确认。")}
            action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("重新扫描")}</Button>}
          />
        )}
      </ToolPageShell>

      <Drawer open={detail !== null} onClose={() => setDetail(null)} title={
        <BreadcrumbBack parent={tt("右键菜单清理")} current={detail?.displayName ?? tt("右键菜单项详情")} onBack={() => setDetail(null)} size={12} />
      }>
        {detail && (
          <div className="space-y-5">
            <div>
              <h2 className="text-lg font-semibold">{detail.displayName}</h2>
              <p className="mt-1 text-sm text-text-muted">
                {detail.exeStatus === "missing" ? tt("目标程序已不存在") : detail.exeStatus === "unknown" ? tt("无法判定目标程序") : tt("目标程序正常")}
              </p>
            </div>
            <dl className="space-y-3 text-sm">
              <div><dt className="text-xs text-text-muted">{tt("注册表路径")}</dt><dd className="mt-1 break-all rounded bg-surface-2 px-2.5 py-2 font-mono text-xs">{detail.registryPath}</dd></div>
              <div><dt className="text-xs text-text-muted">{tt("目标程序")}</dt><dd className="mt-1 break-all text-text-secondary">{detail.exePath || tt("未提供")}</dd></div>
              <div><dt className="text-xs text-text-muted">{tt("命令")}</dt><dd className="mt-1 break-all text-text-secondary">{detail.command || tt("未提供")}</dd></div>
            </dl>
          </div>
        )}
      </Drawer>

      <Drawer open={confirmOpen} onClose={() => setConfirmOpen(false)} title={tt("确认清理右键菜单项")}>
        <div className="flex min-h-0 flex-1 flex-col">
          <div className="min-h-0 flex-1 overflow-auto px-5 py-4">
            <div className="mb-3 rounded-lg bg-redownload-soft px-3 py-2 text-xs text-redownload">
              {tt("注册表键无法进回收站：删除前会先导出 .reg 备份，备份失败将拒绝删除。如需恢复，双击备份文件即可。")}
            </div>
            {selectedEntries.map((e) => (
              <div key={e.id} className="border-b border-border/60 py-3">
                <div className="text-sm font-medium">{e.displayName}</div>
                <code className="mt-0.5 block truncate font-mono text-2xs text-text-muted">{e.registryPath}</code>
              </div>
            ))}
          </div>
          <div className="flex justify-end gap-2 border-t border-border px-5 py-4">
            <Button variant="ghost" onClick={() => setConfirmOpen(false)}>{tt("取消")}</Button>
            <Button variant="primary" icon={Trash2} disabled={deleting} onClick={() => void runDelete()}>
              {tt("备份并删除（{n}）", { n: selectedEntries.length })}
            </Button>
          </div>
        </div>
      </Drawer>
    </>
  );
}
