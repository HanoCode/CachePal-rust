import {
  CheckCircle2,
  Download,
  AlertTriangle,
  Folder,
  MessagesSquare,
  Cpu,
  ScrollText,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { ItemKind, Regenerability } from "@/services/types";
import { t } from "@/lib/i18n";
import { Hint } from "@/components/Hint";

/** Pill shell: fixed height (--control-h-sm), uniform type, rounded capsule. */
function Pill({
  tone,
  children,
  title,
  icon: Icon,
}: {
  tone: "regenerable" | "redownload" | "destructive" | "neutral";
  children: React.ReactNode;
  title?: string;
  icon?: LucideIcon;
}) {
  const tones: Record<typeof tone, string> = {
    regenerable: "bg-regenerable-soft text-regenerable",
    redownload: "bg-redownload-soft text-redownload",
    destructive: "bg-destructive-soft text-destructive",
    neutral: "bg-surface-2 text-text-secondary border border-border",
  };
  return (
    <Hint content={title}><span
      className={`inline-flex h-[var(--control-h-sm)] items-center gap-1 rounded-full px-2 text-2xs font-medium whitespace-nowrap ${tones[tone]}`}
    >
      {Icon && <Icon size={10} />}
      {children}
    </span></Hint>
  );
}

/**
 * Regenerability badge — the ONLY colored risk signal (§2.1). Color maps to
 * delete consequence, name matches semantics.
 */
const REGEN_LABEL: Record<Regenerability, string> = {
  regenerable: "可再生",
  redownload: "需重新下载",
  destructive: "不可恢复",
};

export function RegenerabilityPill({ value }: { value: Regenerability }) {
  const icon = { regenerable: CheckCircle2, redownload: Download, destructive: AlertTriangle }[value];
  return (
    <Pill tone={value} icon={icon} title={t("删除后果：{v}", { v: t(REGEN_LABEL[value]) })}>
      {t(REGEN_LABEL[value])}
    </Pill>
  );
}

/** Type pill — neutral, carries NO risk color (§2.2). Labels cover ALL core
    Kind values (internal/core/scan/scanner.go); unknown kinds fall back to the
    raw value so the pill is never blank. */
const KIND_LABEL: Record<ItemKind, string> = {
  cache: "缓存",
  session: "会话",
  model: "模型",
  log: "日志",
};

export function TypePill({ value }: { value: ItemKind }) {
  const icon = { cache: Folder, session: MessagesSquare, model: Cpu, log: ScrollText }[value];
  return (
    <Pill tone="neutral" icon={icon}>
      {t(KIND_LABEL[value] ?? value)}
    </Pill>
  );
}
