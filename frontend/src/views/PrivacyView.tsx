import { useCallback, useEffect, useMemo, useState } from "react";
import { AlertTriangle, CheckCircle2, ChevronRight, ExternalLink, RefreshCw, RotateCcw, ShieldAlert, ShieldCheck, Trash2, X } from "lucide-react";
import { Button } from "@/components/Button";
import { Drawer } from "@/components/Drawer";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { SizeText } from "@/components/SizeText";
import { ToolEmptyState } from "@/components/FileScanIntro";
import { ToolPageShell, toolRowBase } from "@/components/ToolPageShell";
import { ScanState } from "@/components/ScanState";
import { useT } from "@/lib/i18n";
import { useToastStore } from "@/stores/toastStore";
import {
  cancelPrivacyScan,
  confirmPrivacy,
  executePrivacy,
  openPrivacySettings,
  preparePrivacy,
  scanPrivacy,
  undoPrivacy,
  type PrivacyConfirmDTO,
  type PrivacyExecuteDTO,
  type PrivacyItemDTO,
  type PrivacyPermissionDTO,
  type PrivacyPlanDTO,
  type PrivacyScanDTO,
} from "@/services/api";

/**
 * 隐私清理页（vibe-coding 设计 §2.5 / §3.6）。
 *
 * 只纳入可解释的浏览器缓存/历史/Cookies/站点数据与最近记录；密码、钥匙串、
 * token、AI 会话结构性排除。Cookies/站点数据需二次确认；所有清理先生成清单、
 * 显式确认，再经系统回收站，可用任务 ID 撤销。
 */
export function PrivacyView() {
  const tt = useT();
  const showToast = useToastStore((s) => s.show);
  const [scan, setScan] = useState<PrivacyScanDTO | null>(null);
  const [loading, setLoading] = useState(false);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [plan, setPlan] = useState<PrivacyPlanDTO | null>(null);
  const [token, setToken] = useState<PrivacyConfirmDTO | null>(null);
  const [drawer, setDrawer] = useState(false);
  const [secondConfirm, setSecondConfirm] = useState(false);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<PrivacyExecuteDTO | null>(null);
  const [resultOpen, setResultOpen] = useState(false);
  const [openingSettings, setOpeningSettings] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const s = await scanPrivacy();
      if (s.cancelled) {
        showToast(tt("扫描已取消"), "info");
        return; // 保留上次结果，不覆盖
      }
      setScan(s);
      setSelected(new Set());
      setPlan(null);
      setToken(null);
      setResult(null);
      if (s.err && !s.permission) showToast(s.err, "error");
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setLoading(false);
    }
  }, [showToast, tt]);

  const onOpenPermissionSettings = async () => {
    setOpeningSettings(true);
    try {
      const err = await openPrivacySettings();
      if (err) showToast(err, "error");
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setOpeningSettings(false);
    }
  };

  useEffect(() => {
    void load();
  }, [load]);

  const items = useMemo(() => scan?.items ?? [], [scan]);
  const permission = useMemo(() => scan?.permission ?? null, [scan]);
  const cleanable = useMemo(() => items.filter((i) => !i.excluded), [items]);
  const hasSecond = useMemo(
    () => cleanable.some((i) => selected.has(i.id) && i.requiresSecondConfirm),
    [cleanable, selected],
  );
  const totalBytes = useMemo(
    () => cleanable.filter((i) => selected.has(i.id)).reduce((a, i) => a + i.sizeBytes, 0),
    [cleanable, selected],
  );

  const toggle = (id: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  /** 仅对可清理项全选；excluded 项不纳入。 */
  const allCleanableSelected = cleanable.length > 0 && cleanable.every((i) => selected.has(i.id));
  const toggleAll = () => {
    setSelected((prev) => {
      const next = new Set(prev);
      for (const i of cleanable) {
        if (allCleanableSelected) next.delete(i.id);
        else next.add(i.id);
      }
      return next;
    });
  };

  const onPrepare = async () => {
    if (!scan || selected.size === 0) return;
    setRunning(true);
    try {
      const p = await preparePrivacy(scan.scanId, [...selected]);
      if (p.err) {
        showToast(p.err, "error");
        return;
      }
      setPlan(p);
      setSecondConfirm(false);
      setDrawer(true);
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setRunning(false);
    }
  };

  const onConfirm = async () => {
    if (!plan) return;
    setRunning(true);
    try {
      const c = await confirmPrivacy(plan.planId, (plan.items ?? []).map((i) => i.id), secondConfirm);
      if (c.err) {
        showToast(c.err, "error");
        return;
      }
      setToken(c);
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setRunning(false);
    }
  };

  const onExecute = async () => {
    if (!token) return;
    setRunning(true);
    try {
      const r = await executePrivacy(token);
      if (r.err) {
        showToast(r.err, "error");
        return;
      }
      setResult(r);
      setDrawer(false);
      setResultOpen(true);
      void load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setRunning(false);
    }
  };

  const onUndo = async (taskId: string) => {
    setRunning(true);
    try {
      const r = await undoPrivacy(taskId);
      if (r.err) {
        showToast(r.err, "error");
        return;
      }
      showToast(tt("已恢复 {n} 项", { n: (r.restored ?? []).length }), "success");
      setResultOpen(false);
      void load();
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setRunning(false);
    }
  };

  return (
    <>
      <ToolPageShell
        title={tt("隐私清理")}
        subtitle={tt("可解释的浏览数据与最近记录清理，先确认、再进回收站")}
        bodyClassName="pt-4"
        actions={
          <>
            {loading && (
              <Button variant="secondary" size="sm" icon={X} onClick={() => void cancelPrivacyScan()}>
                {tt("取消扫描")}
              </Button>
            )}
            {(loading || cleanable.length > 0) && (
              <Button variant="primary" size="sm" icon={RefreshCw} spinning={loading} onClick={() => void load()}>
                {tt("重新扫描")}
              </Button>
            )}
          </>
        }
        footer={
          <div className="flex w-full items-center justify-between gap-3">
            <span className="text-xs text-text-muted">
              {selected.size > 0
                ? tt("已选 {n} 项 · {size}", { n: selected.size, size: tt("{s}", { s: formatBytes(totalBytes) }) })
                : tt("先生成清单再确认，清理结果进入回收站")}
            </span>
            <div className="flex items-center gap-2">
              <Button variant="ghost" size="sm" disabled={cleanable.length === 0 || running} onClick={toggleAll}>
                {allCleanableSelected ? tt("取消全选") : tt("全选")}
              </Button>
              <Button variant="danger" size="sm" icon={Trash2} disabled={selected.size === 0 || running} onClick={() => void onPrepare()}>
                {tt("生成清理清单")}
              </Button>
            </div>
          </div>
        }
      >
        {permission && (
          <PermissionGuidance
            permission={permission}
            loading={loading}
            openingSettings={openingSettings}
            onOpenSettings={() => void onOpenPermissionSettings()}
            onRescan={() => void load()}
            showRescan={cleanable.length > 0}
            tt={tt}
          />
        )}

        <div className="mx-5 mb-4 flex items-start gap-2 rounded-lg border border-border bg-surface-2/40 px-3 py-2 text-xs text-text-muted">
          <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0" />
          <div className="min-w-0 space-y-1">
            <p>{scan?.boundary ?? tt("仅清理本机能定位的隐私数据，全部进入回收站，可撤销。")}</p>
            {scan && (scan.exclusions ?? []).length > 0 && (
              <p>{tt("不纳入：{list}", { list: (scan.exclusions ?? []).join("、") })}</p>
            )}
          </div>
        </div>

        {scan && (
          <div className="mx-5 mb-4">
            <AIAnalysisCard
              mode="result"
              domain="privacy"
              scanResult={scan}
              compact
              onAdvice={(advice) => {
                // 查看/定位：按条目 id 勾选对应可清理项，让清单立即可见。
                if (advice.action === "show_details" || advice.action === "navigate_to") {
                  setSelected((prev) => new Set(prev).add(advice.target));
                } else if (advice.action === "run_scan") {
                  void load();
                }
              }}
            />
          </div>
        )}

        {loading && !scan ? (
          <ScanState
            title={tt("正在扫描隐私数据")}
            description={tt("读取浏览器缓存、历史与最近记录，只读不改动")}
            rows={5}
          />
        ) : cleanable.length === 0 && !loading ? (
          <ToolEmptyState
            title={permission ? tt("权限不足，部分隐私数据未纳入扫描") : tt("未发现可清理的隐私数据")}
            description={permission
              ? tt("完成系统授权后点击“重新扫描”，未授权的项目不会进入清理清单。")
              : tt("本机未检测到可定位的浏览器缓存、历史或最近记录。")}
            action={<Button variant="primary" icon={RefreshCw} onClick={() => void load()}>{tt("重新扫描")}</Button>}
          />
        ) : (
          <div className="space-y-1">
            {items.map((item) => (
              <PrivacyRow
                key={item.id}
                item={item}
                selected={selected.has(item.id)}
                onSelect={() => toggle(item.id)}
                tt={tt}
              />
            ))}
          </div>
        )}
      </ToolPageShell>

      <Drawer
        open={drawer}
        onClose={() => (running ? undefined : setDrawer(false))}
        dismissible={!running}
        title={tt("确认隐私清理")}
      >
        <div className="space-y-4 text-sm">
          <p className="text-xs text-text-muted">{plan?.boundary}</p>
          <div className="space-y-2">
            {(plan?.items ?? []).map((it) => (
              <div key={it.id} className={`flex ${toolRowBase} items-start gap-3`}>
                <div className="min-w-0 flex-1">
                  <div className="truncate text-sm">{it.app} · {it.category}</div>
                  <div className="mt-1 break-all font-mono text-2xs text-text-muted">{it.path}</div>
                  <div className="mt-1 text-xs text-text-muted">{it.consequence}</div>
                </div>
                <span className="shrink-0 text-xs"><SizeText bytes={it.sizeBytes} /></span>
              </div>
            ))}
          </div>

          {hasSecond && (
            <label className="flex items-start gap-2 rounded-lg border border-warning/40 bg-warning/10 px-3 py-2 text-xs">
              <input
                type="checkbox"
                className="mt-0.5 shrink-0"
                checked={secondConfirm}
                onChange={(e) => setSecondConfirm(e.target.checked)}
              />
              <span>{tt("我了解清理 Cookies / 站点数据会导致已登录站点退出，且这是不可自动恢复的登录状态。")}</span>
            </label>
          )}

          {!token ? (
            <Button variant="primary" icon={ShieldCheck} spinning={running} disabled={running || (hasSecond && !secondConfirm)} onClick={() => void onConfirm()}>
              {tt("确认以上清单")}
            </Button>
          ) : (
            <div className="space-y-3">
              <div className="flex items-center gap-2 text-xs text-success">
                <CheckCircle2 className="h-4 w-4" />
                {tt("清单已确认，点击下方执行：数据将移入系统回收站。")}
              </div>
              <Button variant="danger" icon={Trash2} spinning={running} disabled={running} onClick={() => void onExecute()}>
                {tt("移入回收站")}
              </Button>
            </div>
          )}
        </div>
      </Drawer>

      <Drawer
        open={resultOpen}
        onClose={() => (running ? undefined : setResultOpen(false))}
        dismissible={!running}
        title={tt("隐私清理结果")}
      >
        <div className="space-y-4 text-sm">
          <div className="flex items-center gap-2 text-xs text-text-muted">
            <ShieldCheck className="h-4 w-4" />
            {tt("任务 {id} · 回收站：{bin}", { id: result?.taskId ?? "", bin: result?.trashName ?? "" })}
          </div>
          <div className="space-y-2">
            {(result?.items ?? []).map((it) => (
              <div key={it.id} className={`flex ${toolRowBase} items-start gap-3`}>
                <div className="min-w-0 flex-1">
                  <div className="truncate text-sm">{it.path}</div>
                  {it.error && <div className="mt-1 text-xs text-error">{it.error}</div>}
                </div>
                <span className="shrink-0 text-xs text-text-muted">{it.status}</span>
              </div>
            ))}
          </div>
          {result?.restorable && (result.items ?? []).some((i) => i.status === "moved") && (
            <Button variant="primary" icon={RotateCcw} spinning={running} disabled={running} onClick={() => void onUndo(result.taskId)}>
              {tt("撤销本次清理")}
            </Button>
          )}
        </div>
      </Drawer>
    </>
  );
}

function PermissionGuidance({
  permission,
  loading,
  openingSettings,
  onOpenSettings,
  onRescan,
  showRescan = true,
  tt,
}: {
  permission: PrivacyPermissionDTO;
  loading: boolean;
  openingSettings: boolean;
  onOpenSettings: () => void;
  onRescan: () => void;
  showRescan?: boolean;
  tt: (k: string, p?: Record<string, string | number>) => string;
}) {
  const [showPaths, setShowPaths] = useState(false);
  const paths = permission.affectedPaths ?? [];
  const steps = [
    {
      title: tt(permission.canOpenSettings ? "打开系统设置" : "检查系统权限"),
      body: tt(
        permission.canOpenSettings
          ? "点击“打开完全磁盘访问设置”，前往 macOS 的隐私设置。"
          : "请在系统隐私设置中允许 CachePal 读取相关目录，然后继续下一步。",
      ),
    },
    {
      title: tt("开启 CachePal 权限"),
      body: tt(
        permission.canOpenSettings
          ? "找到 CachePal，开启“完全磁盘访问”；如果已经开启，请重启 CachePal 后再试。"
          : "确认当前用户具有这些目录的读取权限；无法调整时请联系系统管理员。",
      ),
    },
    {
      title: tt("返回并重新扫描"),
      body: tt("回到这个页面点击“重新扫描”，授权成功的项目才会进入清理清单。"),
    },
  ];

  return (
    <div className="mx-5 rounded-xl border border-border bg-surface p-4 shadow-sm">
      <div className="flex items-start gap-3">
        <div className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent">
          <ShieldAlert className="h-5 w-5" />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="text-md font-semibold text-text">{tt(permission.title)}</h2>
            <span className="rounded-full bg-accent-soft px-2 py-0.5 text-2xs text-accent">{tt("待授权")}</span>
          </div>
          <p className="mt-1 text-sm text-text-secondary">{tt(permission.description)}</p>
        </div>
      </div>

      <div className="mt-4 grid gap-2 sm:grid-cols-3">
        {steps.map((step, i) => (
          <div key={step.title} className="min-w-0 rounded-lg border border-border bg-surface-2/40 px-3 py-2.5">
            <div className="flex items-center gap-2">
              <span className="flex size-5 shrink-0 items-center justify-center rounded-md bg-surface text-2xs font-medium text-accent">
                {i + 1}
              </span>
              <p className="truncate text-xs font-medium text-text">{step.title}</p>
            </div>
            <p className="mt-1.5 text-2xs leading-relaxed text-text-muted">{step.body}</p>
          </div>
        ))}
      </div>

      {paths.length > 0 && (
        <div className="mt-3 overflow-hidden rounded-lg border border-border bg-surface-2/30">
          <button
            type="button"
            className="flex w-full items-center gap-2 px-3 py-2 text-left"
            aria-expanded={showPaths}
            onClick={() => setShowPaths((v) => !v)}
          >
            <ChevronRight
              className={`h-4 w-4 shrink-0 text-text-muted transition-transform ${showPaths ? "rotate-90" : ""}`}
            />
            <span className="text-xs text-text-secondary">{tt("受影响项目 {n} 项", { n: paths.length })}</span>
            <span className="ml-auto text-2xs text-text-muted">{showPaths ? tt("收起") : tt("查看路径")}</span>
          </button>
          {showPaths && (
            <ul className="space-y-1 border-t border-border px-3 py-2">
              {paths.map((p) => (
                <li
                  key={p}
                  className="overflow-x-auto whitespace-nowrap rounded-md bg-surface px-2 py-1.5 font-mono text-2xs text-text-muted"
                >
                  {p}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}

      <div className="mt-4 flex flex-wrap items-center justify-end gap-2 border-t border-border pt-3">
        {permission.canOpenSettings && (
          <Button
            variant="primary"
            size="sm"
            icon={ExternalLink}
            spinning={openingSettings}
            disabled={openingSettings}
            onClick={onOpenSettings}
          >
            {tt("打开完全磁盘访问设置")}
          </Button>
        )}
        {showRescan && (
          <Button variant="primary" size="sm" icon={RefreshCw} spinning={loading} disabled={loading} onClick={onRescan}>
            {tt("重新扫描")}
          </Button>
        )}
      </div>
    </div>
  );
}

function PrivacyRow({
  item,
  selected,
  onSelect,
  tt,
}: {
  item: PrivacyItemDTO;
  selected: boolean;
  onSelect: () => void;
  tt: (k: string, p?: Record<string, string | number>) => string;
}) {
  const excluded = Boolean(item.excluded);
  const blocked = Boolean(item.blockedByPermission);
  return (
    <div className={`flex ${toolRowBase} items-center gap-4 ${excluded ? "opacity-60" : ""}`}>
      <input
        type="checkbox"
        className="shrink-0"
        checked={selected && !excluded}
        disabled={excluded}
        onChange={onSelect}
        aria-label={item.id}
      />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2 truncate text-sm">
          {item.app} · {item.category}
          {blocked && (
            <span className="inline-flex items-center gap-1 text-2xs text-destructive">
              <ShieldAlert className="h-3 w-3" />
              {tt("需要权限")}
            </span>
          )}
          {item.requiresSecondConfirm && (
            <span className="inline-flex items-center gap-1 text-2xs text-warning">
              <AlertTriangle className="h-3 w-3" />
              {tt("需二次确认")}
            </span>
          )}
        </div>
        <div className="mt-1 truncate font-mono text-2xs text-text-muted">{item.path || tt("当前剪贴板（只读）")}</div>
        {item.excluded && <div className="mt-1 text-2xs text-text-muted">{item.excluded}</div>}
      </div>
      <span className="shrink-0 text-xs text-text-muted">{excluded ? tt("不纳入") : item.fileCount > 0 ? tt("{n} 项", { n: item.fileCount }) : ""}</span>
      <span className="shrink-0 text-xs"><SizeText bytes={item.sizeBytes} /></span>
    </div>
  );
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
}
