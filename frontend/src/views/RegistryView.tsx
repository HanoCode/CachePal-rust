import { useCallback, useEffect, useState } from "react";
import { RefreshCw, Trash2, X } from "lucide-react";
import { Button } from "@/components/Button";
import { Drawer } from "@/components/Drawer";
import { BreadcrumbBack } from "@/components/BreadcrumbBack";
import { AnalysisIntro } from "@/components/FileScanIntro";
import { EmptyState } from "@/components/EmptyState";
import { ToolPageShell, toolRowClass } from "@/components/ToolPageShell";
import { ScanState } from "@/components/ScanState";
import { useT } from "@/lib/i18n";
import { useSettingsStore } from "@/stores/settingsStore";
import { useToastStore } from "@/stores/toastStore";
import { cancelRegistryScan, deleteRegistryEntries, scanRegistry, type RegistryScan } from "@/services/api";
import { BrandMark } from "@/components/BrandMark";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";

/**
 * 注册表清理页（系统维护模块 M6，仅 Windows；docs/sysmaint-design.md §3.5）。
 * 只扫 HKCR\Applications 文件关联残留（铁证四条件全过才列出）；删除前自动
 * reg.exe export 备份，备份失败整批拒绝；.reg 双击可导入恢复。
 */
export function RegistryView() {
  const settings = useSettingsStore((s) => s.settings);
  const tt = useT();
  const showToast = useToastStore((s) => s.show);

  const enabled = settings.sysmaintRegistry === true;
  const [scan, setScan] = useState<RegistryScan | null>(null);
  const [loading, setLoading] = useState(false);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [detail, setDetail] = useState<RegistryScan["entries"][number] | null>(null);
  const [deleting, setDeleting] = useState(false);
  // 删除完成后的短暂终态反馈（按钮/icon 过渡）
  const [, setJustDeleted] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await scanRegistry();
      if (res.cancelled) {
        showToast(tt("扫描已取消"), "info");
        return; // 保留上次结果，不覆盖
      }
      setScan(res);
      setSelected(new Set()); // 重扫后清空勾选（清单可能已变化）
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
  const selectedEntries = entries.filter((e) => selected.has(e.name));
  const allSelected = entries.length > 0 && entries.every((e) => selected.has(e.name));

  const toggleAll = () => {
    setSelected((prev) => {
      const next = new Set(prev);
      for (const e of entries) {
        if (allSelected) next.delete(e.name);
        else next.add(e.name);
      }
      return next;
    });
  };

  const runDelete = useCallback(async () => {
    setDeleting(true);
    try {
      const res = await deleteRegistryEntries([...selected]);
      setConfirmOpen(false);
      if (res.ok) {
        setJustDeleted(true);
        showToast(tt("已删除 {n} 个条目；备份 .reg 可双击导入恢复", { n: selected.size }));
        setTimeout(() => setJustDeleted(false), 1400);
        void load();
      } else {
        showToast(res.message ?? tt("删除失败"), "error");
      }
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setDeleting(false);
    }
  }, [selected, load, showToast, tt]);

  if (!enabled) {
    return (
      <EmptyState
        title={tt("注册表清理未开启")}
        description={tt("开启后，这里会扫描 Windows 文件关联残留。删除前自动导出 .reg 备份，备份失败不会删除任何键。")}
        actionLabel={tt("启用注册表清理")}
        onAction={() => useSettingsStore.getState().update("sysmaintRegistry", true)}
      />
    );
  }

  return <>
    <ToolPageShell
      title={tt("注册表清理")}
      subtitle={loading ? <ScanState tone="inline" title={tt("正在扫描…")} /> : tt("{n} 条残留 · 只扫文件关联，不碰系统关键区域", { n: entries.length })}
      actions={<>
        {loading && (
          <div className="flex items-center gap-1.5 text-xs text-text-muted" aria-hidden="true">
            <BrandMark variant="sweep" size={14} />
            <span className="loading-dot">.</span><span className="loading-dot">.</span><span className="loading-dot">.</span>
          </div>
        )}
        {loading && (
          <Button variant="secondary" icon={X} size="sm" onClick={() => void cancelRegistryScan()}>{tt("取消扫描")}</Button>
        )}
        {(loading || entries.length > 0) && (
          <Button variant="primary" icon={RefreshCw} size="sm" spinning={loading} disabled={loading} onClick={() => void load()}>{tt("重新扫描")}</Button>
        )}
      </>}
      toolbar={scan?.truncated ? <div className="w-full rounded-lg bg-surface-2 px-3 py-2 text-xs text-text-secondary">{tt("残留条目较多，清理后重新扫描可继续发现")}</div> : undefined}
      bodyClassName={!loading && entries.length === 0 ? "flex flex-col" : ""}
      footer={<>
        <span className="text-xs text-text-muted">{tt("已选")} {selected.size} / {entries.length} {tt("条残留")}</span>
        <div className="flex items-center gap-2">
          <Button variant="ghost" size="sm" disabled={entries.length === 0} onClick={toggleAll}>
            {allSelected ? tt("取消全选") : tt("全选")}
          </Button>
          <Button variant="primary" icon={Trash2} disabled={selected.size === 0 || deleting} onClick={() => setConfirmOpen(true)}>{tt("清理（{n}）", { n: selected.size })}</Button>
        </div>
      </>}
    >
      {loading && <ScanState title={tt("正在扫描注册表残留")} description={tt("只检查文件关联，不读取注册表其他内容")} rows={6} />}
      {!loading && entries.length > 0 && (
        <AIAnalysisCard
          mode="items"
          domain="registry"
          items={entries.map((e) => ({
            id: e.name,
            name: e.name,
            category: "registry",
            risk: e.issue ? "elevated" : "confirm",
            selectable: true,
            note: e.issue || undefined,
          }))}
          compact
          onAdvice={(advice) => {
            if (advice.action === "show_details" || advice.action === "navigate_to") {
              const entry = entries.find((e) => e.name === advice.target);
              if (entry) setDetail(entry);
            } else if (advice.action === "run_scan") {
              void load();
            }
          }}
        />
      )}
      {!loading && entries.map((e) => (
        <div key={e.name} className={toolRowClass}>
          <input
            type="checkbox"
            checked={selected.has(e.name)}
            onChange={(ev) => setSelected((prev) => {
              const next = new Set(prev);
              if (ev.target.checked) next.add(e.name);
              else next.delete(e.name);
              return next;
            })}
            className="shrink-0"
            aria-label={e.name}
          />
          <button type="button" onClick={() => setDetail(e)} className="min-w-0 flex-1 text-left">
            <span className="block truncate font-medium">{e.name}</span>
            <span className="mt-1 block truncate text-xs text-text-muted">{e.issue}</span>
            <code className="mt-0.5 block truncate font-mono text-2xs text-text-secondary">{e.path}</code>
          </button>
          {(e.relatedPaths?.length ?? 0) > 0 && (
            <span className="shrink-0 text-2xs text-text-muted">{tt("关联 {n} 键", { n: e.relatedPaths!.length + 1 })}</span>
          )}
        </div>
      ))}
      {!loading && entries.length === 0 && (
        <AnalysisIntro
          kind="registry"
          title={tt("未发现文件关联残留")}
          description={tt("已检查文件关联残留，当前没有需要清理的条目。可重新扫描确认。")}
          action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("重新扫描")}</Button>}
        />
      )}
    </ToolPageShell>
    <Drawer open={detail !== null} onClose={() => setDetail(null)} title={
      <BreadcrumbBack parent={tt("nav.registry")} current={detail?.name ?? tt("注册表条目详情")} onBack={() => setDetail(null)} size={12} />
    }>
      {detail && <div className="space-y-5"><div><h2 className="text-lg font-semibold">{detail.name}</h2><p className="mt-1 text-sm text-text-muted">{detail.issue}</p></div><dl className="space-y-3 text-sm"><div><dt className="text-xs text-text-muted">{tt("注册表路径")}</dt><dd className="mt-1 break-all rounded bg-surface-2 px-2.5 py-2 font-mono text-xs">{detail.path}</dd></div><div><dt className="text-xs text-text-muted">{tt("关联程序")}</dt><dd className="mt-1 break-all text-text-secondary">{detail.associatedPath || tt("未提供")}</dd></div></dl>{(detail.relatedPaths?.length ?? 0) > 0 && <div><h3 className="mb-2 text-xs text-text-muted">{tt("关联键")}</h3><div className="space-y-2">{detail.relatedPaths?.map((path) => <code key={path} className="block break-all rounded bg-surface-2 px-2.5 py-2 text-2xs">{path}</code>)}</div></div>}</div>}
    </Drawer>
    {/* 确认抽屉：备份先行说明 + 勾选清单（destructive 语义由文案与描边按钮承担）。 */}
    <Drawer open={confirmOpen} onClose={() => setConfirmOpen(false)} title={tt("确认清理注册表条目")}>
      <div className="flex min-h-0 flex-1 flex-col">
        <div className="min-h-0 flex-1 overflow-auto px-5 py-4">
          <div className="mb-3 rounded-lg bg-redownload-soft px-3 py-2 text-xs text-redownload">
            {tt("注册表键无法进回收站：删除前会先导出 .reg 备份，备份失败将拒绝删除。如需恢复，双击备份文件即可。")}
          </div>
          {selectedEntries.map((e) => (
            <div key={e.name} className="border-b border-border/60 py-3">
              <div className="text-sm font-medium">{e.name}</div>
              <code className="mt-0.5 block truncate font-mono text-2xs text-text-muted">{e.path}</code>
              <div className="mt-0.5 truncate text-2xs text-text-muted">{e.issue}</div>
            </div>
          ))}
        </div>
        <div className="flex justify-end gap-2 border-t border-border px-5 py-4">
          <Button variant="ghost" onClick={() => setConfirmOpen(false)}>{tt("取消")}</Button>
          <Button variant="primary" icon={Trash2} disabled={deleting} onClick={() => void runDelete()}>{tt("备份并删除（{n}）", { n: selectedEntries.length })}</Button>
        </div>
      </div>
    </Drawer>
  </>;
}
