import { useEffect, useRef, useState } from "react";
import { PackagePlus, Search } from "lucide-react";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { useT } from "@/lib/i18n";
import {
  browseSkillRepository,
  installCatalogSkill,
  listSkillInstallTargets,
  searchSkillCatalog,
} from "@/services/api";
import type {
  SkillCatalogEntry,
  SkillCatalogInstallResult,
  SkillDiscoveryEntry,
  SkillInstallTarget,
  SkillOrigin,
} from "@/services/types";
import { Hint } from "@/components/Hint";

/**
 * 添加技能弹窗（对齐 cleanzo SkillCatalog 的仓库浏览 + skills.sh 发现两路）。
 * 本地目录 / ZIP 导入与来源绑定不复刻（CachePal 技能页暂无此需求）。
 */

/** 后端错误码 → 文案。 */
function catalogError(t: (k: string) => string, error: string): string {
  const map: Record<string, string> = {
    "invalid-repository": t("请输入 GitHub 的 owner/repo 或仓库地址。"),
    "invalid-ref": t("分支或标签格式有误。"),
    "invalid-skill-path": t("请输入仓库内的相对目录。"),
    "destination-exists": t("目标目录已有同名技能。"),
    mismatch: t("上游已变化，请重新浏览仓库并选择。"),
    "not-found": t("找不到选中的技能目录。"),
    "too-many-skills": t("仓库内技能过多，请指定子目录。"),
    truncated: t("GitHub 返回的目录树不完整。"),
    "git-owned": t("Git 工作区使用自身的远端作为来源。"),
    "invalid-query": t("请输入 2～200 字的搜索词。"),
    "invalid-install-target": t("请选择至少一个安装目标。"),
    "no-origin": t("该技能没有可识别的来源。"),
    modified: t("技能有本地改动，需要覆盖确认。"),
    "not-a-skill": t("不是有效的技能目录（缺少 SKILL.md 或不在技能根目录下）。"),
    "rate-limited": t("GitHub 请求被限流，请稍后重试。"),
  };
  if (error.startsWith("installed-source-not-saved")) return `${t("文件已安装，但没有保存来源。")} ${error}`;
  return map[error] ?? error;
}

const inputClass =
  "h-8 w-full min-w-0 rounded-md border border-border bg-surface px-2.5 text-xs outline-none focus:border-accent";

type CatalogMode = "repo" | "discover";

export function SkillCatalogButton({
  disabled,
  onChanged,
}: {
  disabled?: boolean;
  onChanged: () => void | Promise<void>;
}) {
  const tt = useT();
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button variant="secondary" size="sm" icon={PackagePlus} disabled={disabled} onClick={() => setOpen(true)}>
        {tt("添加技能")}
      </Button>
      {open && <SkillCatalogModal onClose={() => setOpen(false)} onChanged={onChanged} />}
    </>
  );
}

function SkillCatalogModal({ onClose, onChanged }: { onClose: () => void; onChanged: () => void | Promise<void> }) {
  const tt = useT();
  const t = tt as unknown as (key: string, params?: Record<string, unknown>) => string;
  const [mode, setMode] = useState<CatalogMode>("repo");
  const [repo, setRepo] = useState("");
  const [ref, setRef] = useState("");
  const [subdir, setSubdir] = useState("");
  const [query, setQuery] = useState("");
  const [entries, setEntries] = useState<SkillCatalogEntry[] | null>(null);
  const [discovered, setDiscovered] = useState<SkillDiscoveryEntry[] | null>(null);
  const [selected, setSelected] = useState<SkillCatalogEntry | null>(null);
  const [targets, setTargets] = useState<SkillInstallTarget[]>([]);
  const [chosenDirs, setChosenDirs] = useState<Set<string>>(new Set());
  const [results, setResults] = useState<SkillCatalogInstallResult[] | null>(null);
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  const busyRef = useRef(false);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    void listSkillInstallTargets()
      .then((roots) => {
        if (!mounted.current) return;
        setTargets(roots);
        // 默认勾选第一个目标目录。
        if (roots.length > 0) setChosenDirs(new Set([roots[0].path]));
      })
      .catch((e) => mounted.current && setError(catalogError(t, String((e as Error)?.message ?? e))));
    return () => {
      mounted.current = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function run(action: () => Promise<void>) {
    if (busyRef.current) return;
    busyRef.current = true;
    setPending(true);
    setError("");
    try {
      await action();
    } catch (e) {
      if (mounted.current) setError(catalogError(t, String((e as Error)?.message ?? e)));
    } finally {
      busyRef.current = false;
      if (mounted.current) setPending(false);
    }
  }

  function browse() {
    setEntries(null);
    setSelected(null);
    setResults(null);
    void run(async () => {
      const found = await browseSkillRepository(repo.trim(), ref.trim(), subdir.trim());
      if (mounted.current) setEntries(found);
    });
  }

  function search() {
    setDiscovered(null);
    void run(async () => {
      const found = await searchSkillCatalog(query.trim());
      if (mounted.current) setDiscovered(found);
    });
  }

  function showRepository(item: SkillDiscoveryEntry) {
    setRepo(item.repo);
    setRef("");
    setSubdir("");
    setMode("repo");
    setQuery("");
    setDiscovered(null);
    // 浏览仓库并把与 slug 同名的技能置顶选中。
    void run(async () => {
      const found = await browseSkillRepository(item.repo, "", "");
      if (!mounted.current) return;
      const matching = found.filter((x) => x.name.toLowerCase() === item.slug.toLowerCase());
      setEntries([...matching, ...found.filter((x) => !matching.includes(x))]);
      setSelected(matching.length === 1 ? matching[0] : null);
    });
  }

  function install() {
    if (!selected) return;
    setResults(null);
    const origin: SkillOrigin = selected.origin;
    const dirs = [...chosenDirs];
    void run(async () => {
      const result = await installCatalogSkill(origin, dirs);
      if (mounted.current) setResults(result);
      if (result.some((r) => !r.error || r.error.startsWith("installed-source-not-saved"))) await onChanged();
    });
  }

  const dirName = (path: string) => targets.find((x) => x.path === path)?.name ?? path;

  return (
    <Modal open onClose={onClose} label={tt("添加技能")} width={720}>
      <h2 className="text-lg font-semibold">{tt("添加技能")}</h2>
      <p className="mt-1 text-xs text-text-muted">
        {tt("浏览 GitHub 仓库或搜索 skills.sh，把技能安装到所选目录。安装前会校验内容来源。")}
      </p>

      <div className="mt-3 flex gap-2">
        {(["repo", "discover"] as const).map((m) => (
          <button
            key={m}
            type="button"
            aria-pressed={mode === m}
            disabled={pending}
            onClick={() => {
              setMode(m);
              setResults(null);
              setError("");
            }}
            className={`focus-ring interactive rounded-lg px-3 py-1.5 text-xs transition-colors ${
              mode === m
                ? "bg-accent-soft font-medium text-accent"
                : "text-text-secondary hover:bg-surface-2"
            }`}
          >
            {m === "repo" ? tt("GitHub 仓库") : tt("发现技能")}
          </button>
        ))}
      </div>

      {mode === "repo" && (
        <>
          <form
            className="mt-3 grid gap-2 sm:grid-cols-2"
            onSubmit={(e) => {
              e.preventDefault();
              browse();
            }}
          >
            <label className="text-xs text-text-secondary sm:col-span-2">
              {tt("仓库地址")}
              <input
                className={`${inputClass} mt-1`}
                value={repo}
                onChange={(e) => {
                  setRepo(e.target.value);
                  setEntries(null);
                  setSelected(null);
                }}
                placeholder="owner/repo"
                disabled={pending}
              />
            </label>
            <label className="text-xs text-text-secondary">
              {tt("分支或标签")}
              <input
                className={`${inputClass} mt-1`}
                value={ref}
                onChange={(e) => {
                  setRef(e.target.value);
                  setEntries(null);
                  setSelected(null);
                }}
                placeholder={tt("默认分支")}
                disabled={pending}
              />
            </label>
            <label className="text-xs text-text-secondary">
              {tt("仓库内目录")}
              <input
                className={`${inputClass} mt-1`}
                value={subdir}
                onChange={(e) => {
                  setSubdir(e.target.value);
                  setEntries(null);
                  setSelected(null);
                }}
                placeholder="skills"
                disabled={pending}
              />
            </label>
            <div className="sm:col-span-2">
              <Button type="submit" variant="secondary" size="sm" disabled={pending || !repo.trim()}>
                {tt("浏览仓库")}
              </Button>
            </div>
          </form>
          {entries && (
            <fieldset className="mt-3 max-h-52 overflow-auto rounded-lg border border-border p-2">
              <legend className="px-1 text-xs font-medium">{tt("选择要安装的技能")}</legend>
              {entries.length === 0 ? (
                <p className="px-2 py-3 text-xs text-text-muted">{tt("未找到技能。")}</p>
              ) : (
                entries.map((item) => (
                  <label
                    key={item.origin.path}
                    className="flex cursor-pointer items-start gap-2 rounded-md px-2 py-1.5 hover:bg-surface-2"
                  >
                    <input
                      type="radio"
                      className="mt-1"
                      name="catalog-entry"
                      checked={item.origin.path === selected?.origin.path}
                      onChange={() => {
                        setSelected(item);
                        setResults(null);
                      }}
                      disabled={pending}
                    />
                    <span className="min-w-0 text-sm">
                      <strong>{item.name}</strong>{" "}
                      <span className="break-all text-2xs text-text-muted">{item.origin.path || "/"}</span>
                      <CatalogLocalStatus t={t} installed={item.installed} sameName={item.sameName} />
                    </span>
                  </label>
                ))
              )}
            </fieldset>
          )}
        </>
      )}

      {mode === "discover" && (
        <>
          <form
            className="mt-3 flex items-end gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              search();
            }}
          >
            <label className="min-w-40 flex-1 text-xs text-text-secondary">
              {tt("搜索 skills.sh")}
              <input
                type="search"
                className={`${inputClass} mt-1`}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                disabled={pending}
              />
            </label>
            <Button type="submit" variant="secondary" size="sm" icon={Search} disabled={pending || query.trim().length < 2}>
              {tt("搜索")}
            </Button>
          </form>
          {discovered && (
            <ul className="mt-3 max-h-56 divide-y divide-border overflow-auto rounded-lg border border-border">
              {discovered.length === 0 ? (
                <li className="px-3 py-4 text-center text-xs text-text-muted">{tt("未找到技能。")}</li>
              ) : (
                discovered.map((item) => (
                  <li key={`${item.repo}/${item.slug}`} className="flex items-center justify-between gap-2 px-3 py-2">
                    <div className="min-w-0 text-sm">
                      <strong>{item.name}</strong>
                      <span className="block break-all text-2xs text-text-muted">
                        {item.repo}
                        {item.installs > 0 ? ` · ${item.installs.toLocaleString()}` : ""}
                      </span>
                      <CatalogLocalStatus t={t} installed={item.installed} sameName={item.sameName} />
                    </div>
                    <Button variant="ghost" size="sm" disabled={pending} onClick={() => showRepository(item)}>
                      {tt("查看仓库")}
                    </Button>
                  </li>
                ))
              )}
            </ul>
          )}
        </>
      )}

      {/* 安装目标：设置中的技能根目录。 */}
      {mode === "repo" && selected && (
        <fieldset className="mt-3 rounded-lg border border-border p-2" disabled={pending}>
          <legend className="px-1 text-xs font-medium">{tt("安装到")}</legend>
          <div className="flex flex-wrap gap-x-4 gap-y-1.5">
            {targets.map((root) => (
              <Hint content={root.path}><label key={root.path} className="flex cursor-pointer items-center gap-1.5 text-xs">
                <input
                  type="checkbox"
                  checked={chosenDirs.has(root.path)}
                  onChange={(e) => {
                    setChosenDirs((prev) => {
                      const next = new Set(prev);
                      if (e.target.checked) next.add(root.path);
                      else next.delete(root.path);
                      return next;
                    });
                  }}
                />
                {root.name}
              </label></Hint>
            ))}
          </div>
          <p className="mt-2 text-2xs text-text-muted">{tt("安装会将技能文件写入所选目录，请确认来源可信。")}</p>
        </fieldset>
      )}

      {error && <p role="alert" className="mt-3 break-words text-sm text-destructive">{error}</p>}
      {results && (
        <ul aria-live="polite" className="mt-3 max-h-28 space-y-1 overflow-auto text-xs">
          {results.map((r) => (
            <li key={r.path} className="break-all">
              <strong>{dirName(r.path)}</strong> · {r.error ? catalogError(t, r.error) : tt("安装完成")}
            </li>
          ))}
        </ul>
      )}

      <div className="mt-4 flex justify-end gap-2">
        <Button variant="secondary" disabled={pending} onClick={onClose}>
          {tt("关闭")}
        </Button>
        {mode === "repo" && (
          <Button variant="primary" disabled={pending || !selected || chosenDirs.size === 0} onClick={install}>
            {pending ? tt("处理中…") : tt("安装选中的技能")}
          </Button>
        )}
      </div>
    </Modal>
  );
}

function CatalogLocalStatus({
  t,
  installed,
  sameName,
}: {
  t: (key: string, params?: Record<string, unknown>) => string;
  installed: string[];
  sameName: string[];
}) {
  if (installed.length === 0 && sameName.length === 0) return null;
  return (
    <span className="block text-2xs text-text-muted">
      {installed.length > 0 && <span className="mr-2">{t("已安装")} · {installed.join(", ")}</span>}
      {sameName.length > 0 && <span>{t("已有同名技能")} · {sameName.join(", ")}</span>}
    </span>
  );
}
