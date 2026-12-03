/** MangoDisk-compatible custom cleanup rule drafts (shared by all scan pages). */
import type {
  CustomCleanupPreferencesDTO,
  CustomCleanupRuleDTO,
} from "../../bindings/github.com/HanoCode/CachePal/internal/services/models.js";

export const CUSTOM_SCHEMA_VERSION = 1;
export const MAX_CUSTOM_RULES = 20;
export const MAX_ROOTS_PER_RULE = 8;
export const MAX_PATTERNS_PER_RULE = 16;
export const MAX_TEXT_LENGTH = 80;
export const MAX_FILTER_DAYS = 3650;
const MEBIBYTE = 1024 * 1024;

export type ModifiedMode = "any" | "olderThan" | "newerThan";

export function createCustomRule(): CustomCleanupRuleDTO {
  return {
    schemaVersion: CUSTOM_SCHEMA_VERSION,
    id: crypto.randomUUID().replace(/[^A-Za-z0-9-]/g, "").slice(0, 64),
    name: "",
    roots: [],
    namePatterns: [],
    minimumMB: -1,
    maximumMB: -1,
    modifiedMode: "any",
    modifiedDays: 30,
    recursive: true,
    removeEmptyDirectories: false,
    sameFilesystem: false,
  };
}

export function cloneCustomRule(rule: CustomCleanupRuleDTO): CustomCleanupRuleDTO {
  return { ...rule, roots: [...(rule.roots ?? [])], namePatterns: [...(rule.namePatterns ?? [])] };
}

export function emptyPreferences(): CustomCleanupPreferencesDTO {
  return { schemaVersion: CUSTOM_SCHEMA_VERSION, includeStandardRules: true, rules: [] };
}

/** Validation mirrors the Go backend; errors are shown only after Save/Scan. */
export function validateCustomRule(rule: CustomCleanupRuleDTO) {
  const patterns = rule.namePatterns ?? [];
  return {
    missingName: rule.name.trim().length === 0,
    missingDirectories: (rule.roots ?? []).length === 0,
    missingPatterns: patterns.length === 0,
    patternsInvalid:
      patterns.length > 0 &&
      (patterns.length > MAX_PATTERNS_PER_RULE ||
        patterns.some(
          (p) =>
            !p.trim() ||
            p.trim().length > MAX_TEXT_LENGTH ||
            /[/\\]/.test(p) ||
            p.includes("**"),
        )),
    sizeRangeInvalid: rule.minimumMB >= 0 && rule.maximumMB >= 0 && rule.minimumMB > rule.maximumMB,
    modifiedTimeInvalid:
      rule.modifiedMode !== "any" &&
      (!Number.isInteger(rule.modifiedDays) || rule.modifiedDays < 1 || rule.modifiedDays > MAX_FILTER_DAYS),
  };
}

export function patternsFromText(value: string): string[] {
  return value.split(",").map((p) => p.trim()).filter(Boolean);
}

export function mbText(value: number): string {
  return value < 0 ? "" : String(value);
}

export function mbFromText(value: string): number {
  if (!value.trim()) return -1;
  const n = Number(value);
  return Number.isFinite(n) && n >= 0 ? n : -1;
}

/** Fingerprint detects unsaved edits without depending on object identity. */
export function preferencesFingerprint(prefs: CustomCleanupPreferencesDTO): string {
  return JSON.stringify({
    includeStandardRules: prefs.includeStandardRules,
    rules: (prefs.rules ?? []).map((r) => ({
      ...r,
      roots: [...(r.roots ?? [])],
      namePatterns: [...(r.namePatterns ?? [])],
    })),
  });
}

/** Collapse a newly added directory into an existing parent (and vice versa). */
export function mergeRoots(existing: string[], incoming: string[]): string[] {
  const cleaned = [...existing];
  for (const raw of incoming) {
    const path = raw.trim();
    if (!path || cleaned.some((p) => p === path || isChild(path, p))) continue;
    const kept = cleaned.filter((p) => !isChild(p, path));
    kept.push(path);
    cleaned.splice(0, cleaned.length, ...kept);
  }
  return cleaned.slice(0, MAX_ROOTS_PER_RULE);
}

function isChild(path: string, parent: string): boolean {
  if (path === parent) return true;
  const prefix = parent.endsWith("/") ? parent : parent + "/";
  return path.startsWith(prefix);
}

export const MB_BYTES = MEBIBYTE;
