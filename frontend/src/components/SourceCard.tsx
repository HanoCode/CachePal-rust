import { t } from "@/lib/i18n";
import { Package } from "lucide-react";
import type { CacheSource } from "@/services/types";
import { TriStateCheckbox } from "@/components/TriStateCheckbox";
import { SizeText } from "@/components/SizeText";
import { RegenerabilityPill } from "@/components/pills";
import { getVendorLogo } from "@/lib/vendors";
import { selectedChildRuleIds } from "@/lib/selectionKeys";

/** 勾选三态：全部选中、部分选中、未选中。 */
export type CheckState = "all" | "partial" | "none";

/**
 * 单条规则的勾选态。
 * - 整条规则在选择集合中 -> all；
 * - 只有其下的子项键 -> partial；
 * - 否则 -> none。
 */
export function ruleCheckState(ruleId: string, selected: Set<string>): CheckState {
  if (selected.has(ruleId)) return "all";
  const touched = selectedChildRuleIds(selected).has(ruleId);
  return touched ? "partial" : "none";
}

/** 卡片勾选态：只统计可选项，全部可选项都是 all 才是 all。 */
export function sourceCheckState(source: CacheSource, selected: Set<string>): CheckState {
  const ids = source.items.filter((i) => i.selectable !== false).map((i) => i.id);
  if (ids.length === 0) return "none";
  const states = ids.map((id) => ruleCheckState(id, selected));
  if (states.every((s) => s === "all")) return "all";
  return states.some((s) => s !== "none") ? "partial" : "none";
}

/** 卡片下所有项的合计大小。排序比较器里会反复调用，这里按来源对象缓存求和结果。 */
const sourceBytesCache = new WeakMap<CacheSource, number>();

export function sourceBytes(source: CacheSource): number {
  const cached = sourceBytesCache.get(source);
  if (cached !== undefined) return cached;
  const total = source.items.reduce((a, i) => a + i.bytes, 0);
  sourceBytesCache.set(source, total);
  return total;
}

/**
 * 卡片背景按勾选态用 HSL 分层着色，不使用纯色填充：
 * 全选最深、部分选中较浅、未选保持卡片原色，三种状态一眼可辨。
 * 色相取品牌橙（24°），通过亮度与透明度区分层次，深浅主题下都可读。
 */
function cardTint(state: CheckState): { background: string; borderColor: string } | undefined {
  if (state === "all") {
    return { background: "hsl(24 90% 50% / 0.16)", borderColor: "hsl(24 90% 50% / 0.55)" };
  }
  if (state === "partial") {
    return { background: "hsl(24 90% 50% / 0.07)", borderColor: "hsl(24 90% 50% / 0.3)" };
  }
  return undefined;
}

/** 汇总页上的一张来源卡片：logo、名称、大小与三态勾选。 */
export function SourceCard({
  source,
  state,
  onToggle,
  onOpen,
}: {
  source: CacheSource;
  state: CheckState;
  onToggle: () => void;
  onOpen: () => void;
}) {
  const logo = getVendorLogo(source.vendor);
  // 勾选态完全由真实的选择集合推导，不再用 DefaultSelected 覆盖，
  // 否则点击后视觉不变，看起来就像无法勾选。
  // 没有任何可选项（全部 selectable=false）时禁用勾选框。
  const hasSelectable = source.items.some((i) => i.selectable !== false);
  return (
    <div className="card flex flex-col gap-3 p-4" style={cardTint(state)}>
      <div className="flex items-start justify-between gap-2">
        <TriStateCheckbox
          checked={state === "all"}
          indeterminate={state === "partial"}
          disabled={!hasSelectable}
          onChange={onToggle}
          label={t("选择 {n}", { n: source.name })}
        />
        <RegenerabilityPill value={source.worstRegenerability} />
      </div>
      <button type="button" onClick={onOpen} className="icon-tilt focus-ring flex min-w-0 flex-col items-start gap-3 text-left">
        <span className="flex h-10 w-10 items-center justify-center rounded-xl bg-surface-2">
          {logo ? (
            <img src={logo} alt="" className="h-6 w-6 object-contain" />
          ) : (
            <Package size={20} className="text-text-secondary" />
          )}
        </span>
        <span className="w-full truncate text-md font-semibold">{source.name}</span>
      </button>
      <div className="flex items-center justify-between text-xs text-text-muted">
        <span>{t("{n} 项", { n: source.items.length })}</span>
        <SizeText bytes={sourceBytes(source)} />
      </div>
    </div>
  );
}
