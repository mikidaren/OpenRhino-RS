import { findCommandSpec, type RhinoCommandContext, type RhinoCommandSpec } from "./commands";

export interface CommandUsageSnapshot {
  readonly recentOrder: readonly string[];
  readonly counts: Readonly<Record<string, number>>;
  readonly prefixLast: Readonly<Record<string, string>>;
}

const STORAGE_KEY = "tomo3d.commandUsage.v1";
const MAX_RECENT = 100;

export const EMPTY_COMMAND_USAGE: CommandUsageSnapshot = {
  recentOrder: [],
  counts: {},
  prefixLast: {},
};

const COMMON_COMMAND_LIST: readonly string[] = [
  "Move", "Copy", "Rotate", "Scale1D", "Scale", "Scale2D", "ScaleNU", "Mirror",
  "Box", "Line", "Polyline", "Rectangle", "Circle", "Arc", "Curve", "InterpCrv",
  "ExtrudeCrv", "ExtrudeSrf", "Offset", "Fillet", "Chamfer", "Trim", "Split", "Extend",
  "Join", "JoinCurves", "Explode", "PlanarSrf", "SrfPt", "Loft", "Sweep1", "Sweep2",
  "Revolve", "PushPull", "BooleanUnion", "BooleanDifference", "BooleanIntersection",
  "Sphere", "Cylinder", "Cone", "Group", "Ungroup", "SelLast", "SelAll",
  "Hide", "Show", "Isolate", "Distance", "Angle", "Make2D",
  "Undo", "Redo", "ZoomExtents", "ZoomSelected", "Block", "Array", "ArrayPolar",
];

const COMMON_COMMAND_PRIORITY = new Map<string, number>(
  COMMON_COMMAND_LIST.map((name, idx) => [name.toLowerCase(), COMMON_COMMAND_LIST.length - idx]),
);

export function loadCommandUsage(): CommandUsageSnapshot {
  try {
    const raw = typeof localStorage !== "undefined" ? localStorage.getItem(STORAGE_KEY) : null;
    if (!raw) return EMPTY_COMMAND_USAGE;
    const parsed = JSON.parse(raw) as Partial<CommandUsageSnapshot>;
    return {
      recentOrder: Array.isArray(parsed.recentOrder)
        ? parsed.recentOrder.filter((x): x is string => typeof x === "string").slice(0, MAX_RECENT)
        : [],
      counts: parsed.counts && typeof parsed.counts === "object" ? { ...parsed.counts } : {},
      prefixLast: parsed.prefixLast && typeof parsed.prefixLast === "object" ? { ...parsed.prefixLast } : {},
    };
  } catch {
    return EMPTY_COMMAND_USAGE;
  }
}

function saveCommandUsage(usage: CommandUsageSnapshot): void {
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(usage));
    }
  } catch {
    // Ignore storage quota or private-mode errors.
  }
}

export function recordCommandUsage(
  canonicalName: string,
  current?: CommandUsageSnapshot,
): CommandUsageSnapshot {
  const name = canonicalName.trim();
  if (!name) return current ?? loadCommandUsage();
  const base = current ?? loadCommandUsage();
  const recentOrder = [name, ...base.recentOrder.filter((x) => x !== name)].slice(0, MAX_RECENT);
  const counts: Record<string, number> = { ...base.counts, [name]: (base.counts[name] ?? 0) + 1 };
  const prefixLast: Record<string, string> = { ...base.prefixLast };
  const lower = name.toLowerCase();
  if (lower.length >= 2) prefixLast[lower.slice(0, 2)] = name;
  if (lower.length >= 3) prefixLast[lower.slice(0, 3)] = name;
  const next: CommandUsageSnapshot = { recentOrder, counts, prefixLast };
  saveCommandUsage(next);
  return next;
}

function usageScore(name: string, usage: CommandUsageSnapshot): number {
  const idx = usage.recentOrder.indexOf(name);
  const recency = idx >= 0 ? (MAX_RECENT - idx) * 10 : 0;
  const freq = Math.min(usage.counts[name] ?? 0, 50) * 4;
  return recency + freq;
}

function commonScore(name: string): number {
  return COMMON_COMMAND_PRIORITY.get(name.toLowerCase()) ?? 0;
}

function suggestionTier(
  spec: RhinoCommandSpec,
  p: string,
  customAliases?: Record<string, string>,
  context?: RhinoCommandContext,
): number {
  if (customAliases) {
    for (const [k, target] of Object.entries(customAliases)) {
      if (k.trim().toLowerCase() === p && findCommandSpec(target, customAliases, context)?.name === spec.name) {
        return 0;
      }
    }
  }
  const lower = spec.name.toLowerCase();
  if (lower === p || spec.aliases.some((a) => a.toLowerCase() === p)) return 1;
  if (lower.startsWith(p)) return 2;
  if (customAliases) {
    for (const [k, target] of Object.entries(customAliases)) {
      if (k.trim().toLowerCase().startsWith(p) && findCommandSpec(target, customAliases, context)?.name === spec.name) {
        return 3;
      }
    }
  }
  if (spec.aliases.some((a) => a.toLowerCase().startsWith(p))) return 4;
  return 5;
}

export function rankSuggestedCommands(
  prefix: string,
  specs: readonly RhinoCommandSpec[],
  usage: CommandUsageSnapshot,
  customAliases?: Record<string, string>,
  context?: RhinoCommandContext,
): RhinoCommandSpec[] {
  const p = prefix.trim().toLowerCase();
  if (!p || specs.length <= 1) return [...specs];
  const lastForPrefix = p.length === 2 || p.length === 3 ? usage.prefixLast[p] : undefined;
  return specs
    .map((spec, index) => ({
      spec,
      index,
      tier: suggestionTier(spec, p, customAliases, context),
      prefixHit: lastForPrefix === spec.name ? 1 : 0,
      uScore: usageScore(spec.name, usage),
      cScore: commonScore(spec.name),
    }))
    .sort((a, b) => {
      if (a.tier !== b.tier) return a.tier - b.tier;
      if (a.tier >= 2) {
        if (a.prefixHit !== b.prefixHit) return b.prefixHit - a.prefixHit;
        if (a.uScore !== b.uScore) return b.uScore - a.uScore;
        if (a.cScore !== b.cScore) return b.cScore - a.cScore;
      }
      return a.index - b.index;
    })
    .map((x) => x.spec);
}

export function resolveFastAutocompleteCommand(
  rawInput: string,
  rankedSuggestions: readonly RhinoCommandSpec[],
  customAliases?: Record<string, string>,
  context?: RhinoCommandContext,
): string {
  const text = rawInput.trim();
  if (!text) return text;
  const exact = findCommandSpec(text, customAliases, context);
  if (exact) {
    const zoom = exact.name === "ZoomExtents" || exact.name === "ZoomSelected";
    return zoom ? text : exact.name;
  }
  if (/^[A-Za-z][A-Za-z0-9]{1,}$/.test(text) && rankedSuggestions.length > 0) {
    const top = rankedSuggestions[0]!;
    const p = text.toLowerCase();
    const nameStarts = top.name.toLowerCase().startsWith(p);
    const aliasStarts = top.aliases.some((a) => a.toLowerCase().startsWith(p));
    const customStarts = !!customAliases && Object.entries(customAliases).some(
      ([k, target]) => k.trim().toLowerCase().startsWith(p) && findCommandSpec(target, customAliases, context)?.name === top.name,
    );
    if (nameStarts || aliasStarts || customStarts) return top.name;
  }
  return text;
}
