import { useMemo, useState } from "react";
import { AlertTriangle, CheckCircle2, GitBranch, RefreshCw, ShieldAlert, Trash2 } from "lucide-react";
import { Button } from "@/components/Button";
import { AIAnalysisCard } from "@/components/AIAnalysisCard";
import { AnalysisIntro, ScanModeButton, type FileScanMode } from "@/components/FileScanIntro";
import { VolumeScanDialog } from "@/components/FileScanModeDialogs";
import { CustomScanDialog } from "@/components/CustomScanDialog";
import { Modal } from "@/components/Modal";
import { SizeText } from "@/components/SizeText";
import { ToolPageShell } from "@/components/ToolPageShell";
import { UnifiedScanProgress } from "@/components/UnifiedScanProgress";
import { formatBytes } from "@/lib/format";
import { useT } from "@/lib/i18n";
import { useProjectsScanStore } from "@/stores/projectsScanStore";
import { useToastStore } from "@/stores/toastStore";
import { WorkbenchService } from "../../bindings/github.com/HanoCode/CachePal/internal/services";
import type {
  Project,
  PurgeOutcome,
} from "../../bindings/github.com/HanoCode/CachePal/internal/core/projects/models.js";
import { Hint } from "@/components/Hint";

/**
 * 项目页：把构建缓存按「项目」而不是按规则组织，并附上 git 状态。
 *
 * verdict 只判断「用户是否可能正在依赖这份构建状态」，不是「能否删除」——
 * 缓存永远可再生。clean 可直接清、review 需显式勾选、blocked 永不清理。
 * 清理调用 core/projects.Purge，与 CLI 共用同一份安全过滤和同一条闸门链。
 */

const VERDICT_META: Record<string, { label: string; className: string; icon: typeof CheckCircle2 }> = {
  clean: { label: "可清理", className: "text-regenerable", icon: CheckCircle2 },
  review: { label: "需确认", className: "text-redownload", icon: ShieldAlert },
  blocked: { label: "不可判定", className: "text-destructive", icon: AlertTriangle },
};

function parseRoots(s: string): string[] {
  return s.split(/[,，\n]/).map((x) => x.trim()).filter(Boolean);
}

export function ProjectsView() {
  const t = useT();
  const showToast = useToastStore((s) => s.show);
  const [roots, setRoots] = useState("");
  const [minMB, setMinMB] = useState("50");
  // 扫描状态挂在全局 store：切菜单后扫描继续，返回时能看到进度与结果。
  const { phase, report, error, startedAt, scan, scanCustom } = useProjectsScanStore();
  const scanning = phase === "scanning";
  const [purgeBusy, setPurgeBusy] = useState(false);
  const loading = scanning || purgeBusy;
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [includeReview, setIncludeReview] = useState(false);
  const [preview, setPreview] = useState<PurgeOutcome | null>(null);
  const [result, setResult] = useState<PurgeOutcome | null>(null);
  const [scanMode, setScanMode] = useState<FileScanMode>("standard");
  const [volumeDialogOpen, setVolumeDialogOpen] = useState(false);
  const [customDialogOpen, setCustomDialogOpen] = useState(false);

  const projects = useMemo(() => report?.projects ?? [], [report]);
  const selectedBytes = useMemo(
    () => projects.filter((p) => selected.has(p.root)).reduce((n, p) => n + p.totalBytes, 0),
    [projects, selected],
  );

  /** rootsOverride 供扫描模式菜单直接用所选范围发起扫描，绕开 setState 异步。 */
  const runScan = (rootsOverride?: string) => {
    setSelected(new Set());
    setResult(null);
    void scan(rootsOverride ?? roots, Number(minMB));
  };

  /** 主按钮沿用当前范围重扫；下拉三项分别切换到默认 / 卷 / 自定义目录。 */
  const selectMode = (mode: FileScanMode) => {
    setScanMode(mode);
    if (mode === "standard") {
      setRoots("");
      runScan("");
    } else if (mode === "volumes") {
      setVolumeDialogOpen(true);
    } else {
      setCustomDialogOpen(true);
    }
  };

  const previewClean = async () => {
    if (selected.size === 0) {
      showToast("请先选择项目", "info");
      return;
    }
    setPurgeBusy(true);
    try {
      const out = await WorkbenchService.PurgeProjects(
        parseRoots(roots),
        [...selected],
        includeReview,
        false,
      );
      setPreview(out);
    } catch (e) {
      showToast(String(e), "error");
    } finally {
      setPurgeBusy(false);
    }
  };

  const confirmClean = async () => {
    if (!preview) return;
    setPurgeBusy(true);
    try {
      const out = await WorkbenchService.PurgeProjects(
        parseRoots(roots),
        [...selected],
        includeReview,
        true,
      );
      setResult(out);
      setPreview(null);
      showToast(`已移入回收站：${formatBytes(out?.reclaimed ?? 0)}`, "success");
      runScan();
    } catch (e) {
      showToast(String(e), "error");
    } finally {
      setPurgeBusy(false);
    }
  };

  const toggle = (p: Project) => {
    if (p.verdict === "blocked") return;
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(p.root)) next.delete(p.root);
      else {
        next.add(p.root);
        // 勾选「需确认」项目即视为已确认纳入本轮；否则 core 的过滤会把它跳过，
        // 用户看到的「已选 N 个」和实际清理数就会对不上。
        if (p.verdict === "review") setIncludeReview(true);
      }
      return next;
    });
  };

  const toolbar = (
    <>
      <label className="flex min-w-0 flex-1 items-center gap-2 text-xs text-text-secondary">
        项目根目录
        <input
          value={roots}
          onChange={(e) => setRoots(e.target.value)}
          placeholder="留空使用规则默认目录（~/code、~/Developer …）"
          className="focus-ring min-w-0 flex-1 rounded-lg border border-border bg-surface-2 px-3 py-1.5 text-xs"
        />
      </label>
      <label className="flex shrink-0 items-center gap-2 text-xs text-text-secondary">
        最小体积
        <input
          type="number"
          min={0}
          value={minMB}
          onChange={(e) => setMinMB(e.target.value)}
          className="focus-ring w-20 rounded-lg border border-border bg-surface-2 px-2 py-1.5 text-xs"
        />
        MB
      </label>
      <Button variant="primary" icon={RefreshCw} disabled={loading} onClick={() => runScan()}>
        {scanning ? "扫描中…" : "扫描项目"}
      </Button>
    </>
  );

  const footer = (
    <>
      <div className="flex min-w-0 flex-col text-xs text-text-muted">
        <span>已选 {selected.size} 个项目 · 约 {formatBytes(selectedBytes)}</span>
        {error && <span className="truncate text-destructive">{error}</span>}
      </div>
      <div className="flex shrink-0 items-center gap-2">
        <label className="flex items-center gap-1.5 text-xs text-text-secondary">
          <input
            type="checkbox"
            checked={includeReview}
            onChange={(e) => setIncludeReview(e.target.checked)}
          />
          包含「需确认」项目
        </label>
        <Button variant="secondary" disabled={loading || selected.size === 0} onClick={() => void previewClean()}>
          预览清理
        </Button>
        <Button variant="primary" icon={Trash2} disabled={loading || selected.size === 0} onClick={() => void previewClean()}>
          清理选中
        </Button>
      </div>
    </>
  );

  return (
    <>
      <ToolPageShell
        title="项目缓存"
        subtitle="按项目汇总构建缓存，读取 git 状态后再决定能不能清；所有删除进回收站、可撤销"
        toolbar={toolbar}
        footer={footer}
        divided={false}
        bodyClassName={!report && !error && !scanning ? "flex flex-col" : ""}
      >
        {scanning && (
          <div className="p-4">
            <UnifiedScanProgress kind="project" progress={{ stage: "analyzing" }} startedAt={startedAt} />
          </div>
        )}
        {!report && !error && !scanning && (
          <AnalysisIntro
            kind="projects"
            title="扫描后按项目查看构建缓存"
            description="汇总各项目的构建缓存与 git 状态，再决定能不能清；只做 stat 与只读 git 查询，不修改任何文件"
            action={
              <ScanModeButton
                mode={scanMode}
                onSelect={selectMode}
                onScan={() => (scanMode === "custom" ? setCustomDialogOpen(true) : runScan())}
                t={t}
                primaryLabel="扫描项目"
                disabled={loading}
                descriptions={{
                  standard: "扫描规则默认目录（~/code、~/Developer …）下的项目构建缓存",
                  volumes: "在所选磁盘中查找项目与构建缓存",
                  custom: "指定项目根目录并设定最小体积后扫描",
                }}
              />
            }
          />
        )}
        {error && !scanning && !report && (
          <div className="m-4 flex flex-col items-center gap-3 rounded-xl border border-border bg-surface p-8 text-center">
            <p className="text-sm text-destructive">{error}</p>
            <Button variant="primary" icon={RefreshCw} onClick={() => runScan()}>重试扫描</Button>
          </div>
        )}
        {report && !scanning && (
          <div className="flex flex-col gap-3 p-4">
            <div className="flex flex-wrap items-center gap-3 text-xs text-text-secondary">
              <span>发现 <b className="tabular text-text">{projects.length}</b> 个项目</span>
              <span>缓存合计 <b className="tabular text-text">{formatBytes(report.totalBytes)}</b></span>
              <span>可直接清理 <b className="tabular text-regenerable">{formatBytes(report.safeBytes)}</b></span>
              {report.countsByVerdict && (
                <span className="text-text-muted">
                  {Object.entries(report.countsByVerdict).map(([k, v]) => `${k} ${v ?? 0}`).join(" · ")}
                </span>
              )}
            </div>
            {result && (
              <div className="rounded-lg border border-regenerable/30 bg-regenerable-soft px-3 py-2 text-xs text-regenerable">
                上次清理：{result.projects?.length ?? 0} 个项目，已移入回收站 {formatBytes(result.reclaimed)}。
                {(result.items ?? []).filter((i) => i.error).length > 0 &&
                  ` ${(result.items ?? []).filter((i) => i.error).length} 个目录被跳过，请查看扫描结果。`}
              </div>
            )}
            {report.note && <div className="text-xs text-text-muted">{report.note}</div>}

            <AIAnalysisCard
              mode="items"
              domain="projects"
              items={projects.map((p) => ({
                id: p.name || p.root,
                name: p.name || p.root,
                category: "project-cache",
                sizeBytes: p.totalBytes,
                itemCount: (p.caches ?? []).length,
                risk: p.verdict,
                selectable: p.verdict !== "blocked",
                note: p.reason || undefined,
              }))}
              compact
              onAdvice={(advice) => {
                if (advice.action === "show_details" || advice.action === "navigate_to") {
                  // 定位建议的项目：勾选它，让清理清单可见。
                  const project = projects.find((p) => (p.name || p.root) === advice.target);
                  if (project) toggle(project);
                } else if (advice.action === "run_scan") {
                  runScan();
                }
              }}
            />

            {projects.map((p) => {
              const meta = VERDICT_META[p.verdict] ?? VERDICT_META.blocked;
              const Icon = meta.icon;
              const checked = selected.has(p.root);
              return (
                <div key={p.root} className={`card p-4 ${p.verdict === "blocked" ? "opacity-70" : ""}`}>
                  <div className="flex items-start gap-3">
                    <input
                      type="checkbox"
                      checked={checked}
                      disabled={p.verdict === "blocked"}
                      onChange={() => toggle(p)}
                      className="mt-1 shrink-0"
                      aria-label={`选择 ${p.name}`}
                    />
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-sm font-medium">{p.name}</span>
                        <span className={`flex items-center gap-1 text-xs ${meta.className}`}>
                          <Icon size={13} /> {meta.label}
                        </span>
                        <span className="text-sm tabular">{formatBytes(p.totalBytes)}</span>
                      </div>
                      <Hint content={p.root}><div className="mt-0.5 truncate text-2xs text-text-muted">{p.root}</div></Hint>
                      <div className="mt-1 flex flex-wrap items-center gap-3 text-2xs text-text-muted">
                        {p.git?.isRepo ? (
                          <>
                            <span className="flex items-center gap-1"><GitBranch size={11} /> {p.git.branch || "HEAD"}</span>
                            {p.git.dirty && <span className="text-redownload">{p.git.dirtyFiles} 个已跟踪文件未提交</span>}
                            {p.git.ahead > 0 && <span className="text-redownload">{p.git.ahead} 个未推送提交</span>}
                            {p.git.idleDays >= 0 && <span>最近提交 {p.git.idleDays} 天前</span>}
                          </>
                        ) : (
                          <span>非 git 仓库</span>
                        )}
                      </div>
                      {p.reason && <div className="mt-1 text-2xs text-text-secondary">{p.reason}</div>}
                      <div className="mt-2 flex flex-col gap-1">
                        {(p.caches ?? []).map((c) => (
                          <div key={c.ruleId + c.path} className="flex items-center gap-2 text-2xs text-text-secondary">
                            <Hint content={c.path}><span className="min-w-0 flex-1 truncate">{c.ruleName}</span></Hint>
                            <SizeText bytes={c.sizeBytes} />
                          </div>
                        ))}
                      </div>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </ToolPageShell>

      <Modal
        open={preview !== null}
        onClose={() => setPreview(null)}
        label="确认清理项目缓存"
        width={480}
        initialFocusSelector="[data-safe-action]"
      >
        <div className="flex flex-col gap-3 text-sm">
          <h2 className="text-base font-semibold">确认清理 {preview?.projects?.length ?? 0} 个项目</h2>
          <p className="text-xs leading-relaxed text-text-secondary">
            这些缓存会移入系统回收站，可撤销。构建缓存删除后会自动重建，首次构建可能变慢。
          </p>
          <div className="rounded-lg border border-border bg-surface-2 px-3 py-2 text-xs">
            预计涉及 {preview?.items?.length ?? 0} 个目录 · {formatBytes(
              (preview?.items ?? []).reduce((n, i) => n + i.freedBytes, 0),
            )}
          </div>
          {(preview?.skipped ?? []).length > 0 && (
            <div className="max-h-32 overflow-auto text-2xs text-text-muted">
              未处理：{(preview?.skipped ?? []).map((s) => `${s.root}（${s.verdict}: ${s.reason}）`).join("；")}
            </div>
          )}
          {preview?.note && <div className="text-2xs text-text-muted">{preview.note}</div>}
          <div className="flex justify-end gap-2 pt-2">
            <Button variant="secondary" onClick={() => setPreview(null)}>取消</Button>
            <Button variant="primary" disabled={loading} onClick={() => void confirmClean()}>确认清理</Button>
          </div>
        </div>
      </Modal>

      <VolumeScanDialog
        open={volumeDialogOpen}
        onClose={() => setVolumeDialogOpen(false)}
        onConfirm={(scanRoots) => {
          setVolumeDialogOpen(false);
          const next = scanRoots.join(", ");
          setRoots(next);
          runScan(next);
        }}
        t={t}
      />
      <CustomScanDialog
        open={customDialogOpen}
        onClose={() => setCustomDialogOpen(false)}
        onScan={({ prefs, prepare }) => {
          const next = (prepare.roots ?? []).join(", ");
          setRoots(next);
          void scanCustom(prepare.scanId, prefs, Number(minMB), next);
        }}
        t={t}
      />
    </>
  );
}
