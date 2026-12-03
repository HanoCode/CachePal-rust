/**
 * 选择键格式，必须与后端 internal/services/task_children.go 保持一致。
 *
 * - 规则键：规则 ID（整条规则一起清理）。
 * - 子项键：规则 ID + U+001F + 绝对路径（只清理该路径下的一层子项）。
 *
 * 后端只信任扫描时登记过的子项键，前端无法凭空指定路径。
 */

export const CHILD_KEY_SEP = "\x1f";

/** 生成子项键。 */
export function childKey(ruleId: string, path: string): string {
  return ruleId + CHILD_KEY_SEP + path;
}

/** 判断是否为子项键。 */
export function isChildKey(key: string): boolean {
  return key.includes(CHILD_KEY_SEP);
}

/** 从任一选择键取出所属规则 ID。 */
export function ruleIdOfKey(key: string): string {
  const i = key.indexOf(CHILD_KEY_SEP);
  return i < 0 ? key : key.slice(0, i);
}

// store 使用不可变 Set；同一份选择集合只建立一次子项规则索引。
const selectedRulesCache = new WeakMap<Set<string>, Set<string>>();
export function selectedChildRuleIds(selected: Set<string>): Set<string> {
  let rules = selectedRulesCache.get(selected);
  if (!rules) {
    rules = new Set<string>();
    for (const key of selected) if (isChildKey(key)) rules.add(ruleIdOfKey(key));
    selectedRulesCache.set(selected, rules);
  }
  return rules;
}
