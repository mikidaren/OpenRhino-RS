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

function safeObject(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}

function ownNumber(obj: Record<string, unknown>, key: string): number {
  if (!Object.prototype.hasOwnProperty.call(obj, key)) return 0;
  const v = obj[key];
  return typeof v === "number" && Number.isFinite(v) ? v : 0;
}

function ownString(obj: Record<string, unknown>, key: string): string | undefined {
  if (!Object.prototype.hasOwnProperty.call(obj, key)) return undefined;
  const v = obj[key];
  return typeof v === "string" ? v : undefined;
}

export function loadCommandUsage(): CommandUsageSnapshot {
  try {
    const raw = typeof localStorage !== "undefined" ? localStorage.getItem(STORAGE_KEY) : null;
    if (!raw) return EMPTY_COMMAND_USAGE;
    const parsed = JSON.parse(raw) as Partial<CommandUsageSnapshot>;
    const recentOrder = Array.isArray(parsed?.recentOrder)
      ? parsed.recentOrder.filter((x): x is string => typeof x === "string").slice(0, MAX_RECENT)
      : [];
    const countsObj = safeObject(parsed?.counts);
    const counts: Record<string, number> = {};
    for (const [k, v] of Object.entries(countsObj)) {
      if (typeof v === "number" && Number.isFinite(v)) counts[k] = v;
    }
    const prefixObj = safeObject(parsed?.prefixLast);
    const prefixLast: Record<string, string> = {};
    for (const [k, v] of Object.entries(prefixObj)) {
      if (typeof v === "string") prefixLast[k] = v;
    }
    return { recentOrder, counts, prefixLast };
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
  const name = (typeof canonicalName === "string" ? canonicalName : "").trim();
  if (!name) return current ?? loadCommandUsage();
  const base = current ?? loadCommandUsage();
  const recentOrder = [name, ...((base?.recentOrder ?? []).filter((x) => x !== name))].slice(0, MAX_RECENT);
  const counts: Record<string, number> = { ...(base?.counts ?? {}) };
  const baseCount = ownNumber(safeObject(base?.counts), name);
  counts[name] = baseCount + 1;
  const prefixLast: Record<string, string> = { ...(base?.prefixLast ?? {}) };
  const lower = name.toLowerCase();
  if (lower.length >= 2) prefixLast[lower.slice(0, 2)] = name;
  if (lower.length >= 3) prefixLast[lower.slice(0, 3)] = name;
  const next: CommandUsageSnapshot = { recentOrder, counts, prefixLast };
  saveCommandUsage(next);
  return next;
}

function usageScore(name: string, usage: CommandUsageSnapshot): number {
  const recent = Array.isArray(usage?.recentOrder) ? usage.recentOrder : [];
  const idx = recent.indexOf(name);
  const recency = idx >= 0 ? (MAX_RECENT - idx) * 10 : 0;
  const counts = safeObject(usage?.counts);
  const freq = Math.min(ownNumber(counts, name), 50) * 4;
  return recency + freq;
}

function commonScore(name: string): number {
  return COMMON_COMMAND_PRIORITY.get((name ?? "").toLowerCase()) ?? 0;
}

function suggestionTier(
  spec: RhinoCommandSpec,
  p: string,
  customAliases?: Record<string, string>,
  context?: RhinoCommandContext,
): number {
  const aliases = safeObject(customAliases) as Record<string, string>;
  if (customAliases && typeof customAliases === "object" && !Array.isArray(customAliases)) {
    for (const [k, target] of Object.entries(customAliases)) {
      if (typeof k !== "string" || typeof target !== "string") continue;
      if (k.trim().toLowerCase() === p && findCommandSpec(target, customAliases, context)?.name === spec?.name) {
        return 0;
      }
    }
  }
  const lower = spec?.name?.toLowerCase?.() ?? "";
  if (lower === p || (Array.isArray(spec?.aliases) && spec.aliases.some((a) => typeof a === "string" && a.toLowerCase() === p))) return 1;
  if (lower.startsWith(p)) return 2;
  if (customAliases && typeof customAliases === "object" && !Array.isArray(customAliases)) {
    for (const [k, target] of Object.entries(customAliases)) {
      if (typeof k !== "string" || typeof target !== "string") continue;
      if (k.trim().toLowerCase().startsWith(p) && findCommandSpec(target, customAliases, context)?.name === spec?.name) {
        return 3;
      }
    }
  }
  if (Array.isArray(spec?.aliases) && spec.aliases.some((a) => typeof a === "string" && a.toLowerCase().startsWith(p))) return 4;
  return 5;
}

export function rankSuggestedCommands(
  prefix: string,
  specs: readonly RhinoCommandSpec[],
  usage: CommandUsageSnapshot,
  customAliases?: Record<string, string>,
  context?: RhinoCommandContext,
): RhinoCommandSpec[] {
  const p = (typeof prefix === "string" ? prefix : "").trim().toLowerCase();
  const safeSpecs = Array.isArray(specs) ? specs : [];
  if (!p || safeSpecs.length <= 1) return [...safeSpecs];
  const prefixLastObj = safeObject(usage?.prefixLast);
  const lastForPrefix = p.length === 2 || p.length === 3
    ? (Object.prototype.hasOwnProperty.call(prefixLastObj, p) ? prefixLastObj[p] : undefined)
    : undefined;
  const lastStr = typeof lastForPrefix === "string" ? lastForPrefix : undefined;
  return safeSpecs
    .map((spec, index) => ({
      spec,
      index,
      tier: suggestionTier(spec, p, customAliases, context),
      prefixHit: lastStr === spec?.name ? 1 : 0,
      uScore: usageScore(spec?.name ?? "", usage),
      cScore: commonScore(spec?.name ?? ""),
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
  picked?: RhinoCommandSpec,
): string {
  const text = (typeof rawInput === "string" ? rawInput : "").trim();
  if (!text && !picked) return text;
  const aliases = customAliases && typeof customAliases === "object" ? customAliases : undefined;
  const exact = findCommandSpec(text, aliases, context);
  // The selected catalog name can itself be a user alias. Find an ordinary
  // invocation that the downstream parser will resolve to that same command.
  const invocation = (spec: RhinoCommandSpec): string => {
    const routesToSpec = (token: string) =>
      /^[A-Za-z0-9_-]+$/.test(token) && findCommandSpec(token, aliases, context)?.name === spec.name;
    if (routesToSpec(spec.name) || !findCommandSpec(spec.name, undefined, context)) return spec.name;
    if (routesToSpec(text)) return text;
    return [...spec.aliases, ...Object.keys(aliases ?? {})].find(routesToSpec) ?? "";
  };
  if (picked) return invocation(picked);
  if (exact) {
    const zoom = exact.name === "ZoomExtents" || exact.name === "ZoomSelected";
    return zoom ? text : invocation(exact);
  }
  if (/^[A-Za-z][A-Za-z0-9]{1,}$/.test(text) && Array.isArray(rankedSuggestions) && rankedSuggestions.length > 0) {
    const top = rankedSuggestions[0]!;
    const p = text.toLowerCase();
    const nameStarts = typeof top?.name === "string" && top.name.toLowerCase().startsWith(p);
    const aliasStarts = Array.isArray(top?.aliases) && top.aliases.some((a: unknown) => typeof a === "string" && a.toLowerCase().startsWith(p));
    const customStarts = !!aliases && !Array.isArray(aliases) && Object.entries(aliases).some(
      ([k, target]) => typeof k === "string" && typeof target === "string" && k.trim().toLowerCase().startsWith(p) && findCommandSpec(target, aliases, context)?.name === top?.name,
    );
    if (nameStarts || aliasStarts || customStarts) return invocation(top);
  }
  return text;
}
