import { readBrandPreference } from "../core/brandStorage";
import { foldsEntireRim } from "../core/geometry/foldsEntireRim";
import { incidentFaceSlideLimit } from "../core/geometry/incidentFaceSlide";
import { preparePushPullBox } from "../core/geometry/pushPullBox";
import { preparePushPullPrism } from "../core/geometry/pushPullPrism";
// Architectural BIM-lite data, Rhino options defaults/storage, and the pure
// TypeScript sub-object (face / edge) selection + PushPull + Inset engine.
//
// Web mesh editing: unlike the legacy vertex flood, picking needs a full edge.
//   * spatial vertex hashing (`Math.round(x * 1e4)`) so even non-welded,
//     flat-shaded triangle soups connect at coincident vertices,
//   * coplanar flood-fill over triangles sharing a complete spatial edge whose
//     normals agree within the angle tolerance and which lie on the seed plane,
//   * PushPull "Extrude" replaces the selected face with an offset copy joined
//     by clean side-wall quads on the region boundary (watertight, manifold),
//   * PushPull "Extend" stretches the coincident selected vertices along the
//     face normal, keeping adjacent faces attached.
//
// Mesh format (see `TriMeshData`): `positions` are [x,y,z] tuples, `indices`
// are triangle indices (empty means a sequential triangle soup) and `edges`
// is a flat list of point pairs (a, b, a, b, ...). Model units are metres,
// matching `ARCH_LEVELS` elevations and the 1-unit construction grid.

import type {
  ArchCategory,
  ArchLevelDef,
  CurveData,
  ArchMaterialDef,
  ArchMaterialId,
  ArchObjectProps,
  RhinoOptionsState,
  RhinoUnitSystem,
  SubObjectSelection,
  TriMeshData,
} from "../types/blueprint";

type Pt = [number, number, number];

/* ===================================================================== */
/* Architectural materials, categories and levels                        */
/* ===================================================================== */

export const ARCH_MATERIALS: ArchMaterialDef[] = [
  { id: "default", name: "Default", nameZh: "默认材质", color: "#b9bec7", roughness: 0.85, metalness: 0.0, opacity: 1 },
  { id: "steel", name: "Steel", nameZh: "钢", color: "#828e9c", roughness: 0.23, metalness: 0.96, opacity: 1 },
  { id: "white-concrete", name: "White Concrete", nameZh: "白色混凝土", color: "#e6e4dc", roughness: 0.91, metalness: 0, opacity: 1 },
  { id: "concrete", name: "Architectural Concrete", nameZh: "清水混凝土", color: "#9b9b94", roughness: 0.92, metalness: 0.0, opacity: 1 },
  { id: "timber", name: "Warm Timber", nameZh: "温润木饰面", color: "#b07d4f", roughness: 0.62, metalness: 0.0, opacity: 1 },
  { id: "glass", name: "Low-E Glass", nameZh: "Low-E 幕墙玻璃", color: "#9fc9da", roughness: 0.08, metalness: 0.12, opacity: 0.38, transparent: true },
  { id: "aluminum", name: "Brushed Aluminum", nameZh: "拉丝铝板", color: "#c8ccd2", roughness: 0.38, metalness: 0.82, opacity: 1 },
  { id: "corten", name: "Corten Steel", nameZh: "耐候钢", color: "#8a4a2b", roughness: 0.78, metalness: 0.35, opacity: 1 },
  { id: "travertine", name: "Travertine", nameZh: "洞石", color: "#d9ccb3", roughness: 0.88, metalness: 0.0, opacity: 1 },
  { id: "plaster", name: "White Plaster", nameZh: "白色涂料", color: "#f2f0eb", roughness: 0.95, metalness: 0.0, opacity: 1 },
  { id: "brick", name: "Red Brick", nameZh: "清水红砖", color: "#a85b4a", roughness: 0.92, metalness: 0.0, opacity: 1 },
  { id: "water", name: "Water", nameZh: "水体", color: "#3d7ea6", roughness: 0.15, metalness: 0.0, opacity: 0.65, transparent: true },
];

export const ARCH_CATEGORIES: { id: ArchCategory; label: string; labelZh: string; defaultColor: string }[] = [
  { id: "Generic", label: "Generic", labelZh: "通用构件", defaultColor: "#b9bec7" },
  { id: "Wall", label: "Wall", labelZh: "墙体", defaultColor: "#d98c5f" },
  { id: "Slab", label: "Slab", labelZh: "楼板", defaultColor: "#9aa3ad" },
  { id: "Column", label: "Column", labelZh: "柱", defaultColor: "#c9a86a" },
  { id: "Beam", label: "Beam", labelZh: "梁", defaultColor: "#b08968" },
  { id: "CurtainWall", label: "Curtain Wall", labelZh: "幕墙", defaultColor: "#7fb3c8" },
  { id: "Roof", label: "Roof", labelZh: "屋面", defaultColor: "#8a9a5b" },
  { id: "Mass", label: "Mass", labelZh: "体块", defaultColor: "#a3a8b8" },
  { id: "Site", label: "Site", labelZh: "场地", defaultColor: "#7d9b76" },
  { id: "Furniture", label: "Furniture", labelZh: "家具", defaultColor: "#c48aa0" },
];

// Blank projects start with NO floors: levels are opt-in BIM data, added
// from the Arch Inspector in BIM mode.
export const DEFAULT_ARCH_LEVELS: ArchLevelDef[] = [];

export function getArchMaterial(id: ArchMaterialId | undefined): ArchMaterialDef {
  const fallback: ArchMaterialDef = {
    id: "default", name: "Default", nameZh: "默认材质", color: "#b9bec7",
    roughness: 0.85, metalness: 0.0, opacity: 1,
  };
  if (!id) return ARCH_MATERIALS.find((m) => m.id === "default") ?? fallback;
  return ARCH_MATERIALS.find((m) => m.id === id) ?? ARCH_MATERIALS.find((m) => m.id === "default") ?? fallback;
}

/* ===================================================================== */
/* Rhino options defaults / storage                                      */
/* ===================================================================== */

export const DEFAULT_RHINO_OPTIONS: RhinoOptionsState = {
  units: "m",
  displayPrecision: 2,
  grid: {
    count: 140,
    minorSpacing: 1,
    majorEvery: 10,
    showAxes: true,
    showGrid: true,
  },
  appearance: {
    language: "en",
    theme: "rhino-dark",
    viewportBgTop: "#18202b",
    viewportBgBottom: "#0c1016",
    selectionColor: "#ffcf4d",
    subObjectColor: "#ffb020",
    accentColor: "#4da3ff",
  },
  render: {
    sunElevationDeg: 42,
    sunAzimuthDeg: 135,
    sunIntensity: 2.2,
    ambientIntensity: 0.55,
    shadowsEnabled: true,
    groundShadowPlane: true,
    exposure: 1.0,
    envStyle: "sky",
  },
  displayOverrides: {
    showEdges: true,
    showIsocurves: false,
    edgeOpacity: 0.85,
    arcticAmbientStrength: 0.65,
    penPaperColor: "#f6f1e6",
    technicalBgColor: "#f2f4f7",
  },
  modelingAids: {
    gridSnapStep: 0.5,
    orthoAngleDeg: 30,
    osnapRadiusPx: 12,
    gumballSize: 1.0,
    pushPullMode: "extrude",
    precisionGuard: true,
    precisionGuardAngleDeg: 2,
  },
  customAliases: {},
};

const RHINO_OPTIONS_STORAGE_KEY = "tomo3d.rhinoOptions.v1";
const UNIT_SYSTEMS: RhinoUnitSystem[] = ["mm", "cm", "m", "ft", "in"];

/** Multipliers converting a model value (metres) into the display unit. */
const UNIT_TO_DISPLAY: Record<RhinoUnitSystem, number> = {
  mm: 1000,
  cm: 100,
  m: 1,
  ft: 1 / 0.3048,
  in: 1 / 0.0254,
};

export function unitScaleLabel(u: RhinoUnitSystem): {
  suffix: string;
  areaSuffix: string;
  volSuffix: string;
  toDisplay: (mmOrModel: number) => number;
} {
  const factor = UNIT_TO_DISPLAY[u] ?? 1;
  const suffix = UNIT_SYSTEMS.includes(u) ? u : "m";
  return {
    suffix,
    areaSuffix: `${suffix}²`,
    volSuffix: `${suffix}³`,
    // Input is in model units (metres); output is in the display unit `u`.
    toDisplay: (mmOrModel: number) => mmOrModel * factor,
  };
}

function cloneRhinoOptions(opts: RhinoOptionsState): RhinoOptionsState {
  return JSON.parse(JSON.stringify(opts)) as RhinoOptionsState;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readScalarSettings<T extends object>(defaults: T, input: unknown): T {
  const settings = { ...defaults };
  if (!isRecord(input)) return settings;
  for (const key of Object.keys(defaults) as (keyof T & string)[]) {
    const value = input[key];
    const expected = defaults[key];
    if (
      (typeof expected === "number" && typeof value === "number" && Number.isFinite(value)) ||
      (typeof expected === "boolean" && typeof value === "boolean") ||
      (typeof expected === "string" && typeof value === "string")
    ) settings[key] = value as T[typeof key];
  }
  return settings;
}

function readOption<T>(value: unknown, options: readonly T[], fallback: T): T {
  return options.find(option => option === value) ?? fallback;
}

/** One parser for persisted settings and imported options files. */
export function parseRhinoOptions(input: unknown): RhinoOptionsState | null {
  if (!isRecord(input)) return null;
  const defaults = DEFAULT_RHINO_OPTIONS;
  const appearance = readScalarSettings(defaults.appearance, input.appearance);
  appearance.language = readOption(appearance.language, ["en", "zh-CN"], defaults.appearance.language);
  appearance.theme = readOption(appearance.theme, ["rhino-dark", "rhino-light"], defaults.appearance.theme);
  const render = readScalarSettings(defaults.render, input.render);
  const envStyles = ["studio", "sky", "overcast"] as const;
  render.envStyle = readOption(render.envStyle, envStyles, defaults.render.envStyle);
  if (isRecord(input.render)) {
    const saved = input.render;
    if (typeof saved.sketchUpEnvironmentPreset === "string") render.sketchUpEnvironmentPreset = saved.sketchUpEnvironmentPreset;
    if (typeof saved.sketchUpEnvironmentBackground === "string") render.sketchUpEnvironmentBackground = saved.sketchUpEnvironmentBackground;
    const lightStyle = envStyles.find(value => value === saved.sketchUpEnvironmentLightStyle);
    if (lightStyle) render.sketchUpEnvironmentLightStyle = lightStyle;
    if (typeof saved.sketchUpSunForShading === "boolean") render.sketchUpSunForShading = saved.sketchUpSunForShading;
    if (typeof saved.sketchUpTimeOffsetMinutes === "number" && Number.isFinite(saved.sketchUpTimeOffsetMinutes)) {
      render.sketchUpTimeOffsetMinutes = saved.sketchUpTimeOffsetMinutes;
    }
  }
  const modelingAids = readScalarSettings(defaults.modelingAids, input.modelingAids);
  modelingAids.pushPullMode = readOption(modelingAids.pushPullMode, ["extrude", "extend"], defaults.modelingAids.pushPullMode);
  modelingAids.precisionGuardAngleDeg = Number.isFinite(modelingAids.precisionGuardAngleDeg)
    ? Math.min(5, Math.max(0.25, modelingAids.precisionGuardAngleDeg))
    : defaults.modelingAids.precisionGuardAngleDeg;
  const displayPrecision = typeof input.displayPrecision === "number" && Number.isFinite(input.displayPrecision)
    ? Math.min(4, Math.max(0, Math.round(input.displayPrecision)))
    : defaults.displayPrecision;
  const customAliases = isRecord(input.customAliases)
    ? Object.fromEntries(Object.entries(input.customAliases).filter((entry): entry is [string, string] => typeof entry[1] === "string"))
    : {};
  return {
    units: readOption(input.units, UNIT_SYSTEMS, defaults.units),
    displayPrecision,
    grid: readScalarSettings(defaults.grid, input.grid),
    appearance,
    render,
    displayOverrides: readScalarSettings(defaults.displayOverrides, input.displayOverrides),
    modelingAids,
    customAliases,
  };
}

export function loadRhinoOptions(): RhinoOptionsState {
  const defaults = cloneRhinoOptions(DEFAULT_RHINO_OPTIONS);
  try {
    if (typeof window === "undefined") return defaults;
    const raw = readBrandPreference(window.localStorage, RHINO_OPTIONS_STORAGE_KEY);
    // First launch only. Keep saved options, project restore and Reset independent.
    if (raw === null) {
      if (/^zh(?:$|-(?:Hans|CN|SG)(?:-|$))/i.test(window.navigator.language)) {
        defaults.appearance.language = "zh-CN";
      }
      return defaults;
    }
    return parseRhinoOptions(JSON.parse(raw)) ?? defaults;
  } catch {
    return defaults;
  }
}

export function saveRhinoOptions(opts: RhinoOptionsState): void {
  try {
    if (typeof window === "undefined") return;
    window.localStorage.setItem(RHINO_OPTIONS_STORAGE_KEY, JSON.stringify(opts));
  } catch {
    // Storage unavailable (private mode / SSR): options simply stay in memory.
  }
}

/* ===================================================================== */
/* Opt-in BIM / Architecture mode                                        */
/* ===================================================================== */

/** localStorage key for the opt-in BIM mode flag (default OFF). */
export const BIM_MODE_STORAGE_KEY = "tomo3d.bimMode.v1";
/** window event dispatched whenever BIM mode changes, so every panel syncs. */
export const BIM_MODE_EVENT = "tomo3d:bimModeChanged";

/** Read the persisted BIM mode flag (false by default / when unavailable). */
export function loadBimMode(): boolean {
  try {
    if (typeof window === "undefined") return false;
    return readBrandPreference(window.localStorage, BIM_MODE_STORAGE_KEY) === "true";
  } catch {
    return false;
  }
}

/** Persist the BIM mode flag and notify other panels via `BIM_MODE_EVENT`. */
export function saveBimMode(enabled: boolean): void {
  try {
    if (typeof window === "undefined") return;
    window.localStorage.setItem(BIM_MODE_STORAGE_KEY, enabled ? "true" : "false");
    window.dispatchEvent(new CustomEvent<boolean>(BIM_MODE_EVENT, { detail: enabled }));
  } catch {
    // Storage unavailable: the toggle still works for this session via state.
  }
}

/* ===================================================================== */
/* Default architectural properties for an object                        */
/* ===================================================================== */

function inferCategory(haystack: string): ArchCategory {
  const s = haystack.toLowerCase();
  if (/(curtain|幕墙|玻璃幕|window|glazing|facade)/.test(s)) return "CurtainWall";
  if (/(column|柱|pillar)/.test(s)) return "Column";
  if (/(beam|梁|lintel)/.test(s)) return "Beam";
  if (/(slab|floor|楼板|楼面|板)/.test(s)) return "Slab";
  if (/(roof|屋面|屋顶)/.test(s)) return "Roof";
  if (/(furniture|chair|table|家具|桌|椅|sofa)/.test(s)) return "Furniture";
  if (/(site|terrain|ground|场地|地形|景观)/.test(s)) return "Site";
  if (/(mass|tower|pavilion|block|体块|塔|楼|building|volume)/.test(s)) return "Mass";
  if (/(wall|墙)/.test(s)) return "Wall";
  return "Generic";
}

function materialFromText(s: string): ArchMaterialId | undefined {
  if (!s) return undefined;
  const text = s.toLowerCase();
  if (/(glass|玻璃)/.test(text)) return "glass";
  if (/(concrete|混凝土)/.test(text)) return "concrete";
  if (/(timber|wood|glulam|胶合木|木)/.test(text)) return "timber";
  if (/(brick|砖)/.test(text)) return "brick";
  if (/(corten|耐候)/.test(text)) return "corten";
  if (/(travertine|洞石|stone|石材)/.test(text)) return "travertine";
  if (/(aluminum|aluminium|铝|metal|steel|钢|mullion|竖梃|竖框|横梃|transom|muntin)/.test(text)) return "aluminum";
  if (/(water|pool|pond|fountain|basin|水池|水体|水面|水景|喷泉)/.test(text) || /^水$/.test(text.trim())) return "water";
  if (/(plaster|paint|涂料|白色)/.test(text)) return "plaster";
  return undefined;
}

function inferMaterialId(category: ArchCategory, name: string, layer: string): ArchMaterialId {
  // The object/material name is authored explicitly; only fall back to the
  // inherited layer, then the category, when it does not identify a material.
  const explicit = materialFromText(name);
  if (explicit) return explicit;
  if (/^(default|默认|默认材质)$/.test(name.trim().toLowerCase())) return "default";
  const inherited = materialFromText(layer);
  if (inherited) return inherited;
  return category === "CurtainWall" ? "glass" : "default";
}

export function defaultArchProps(mesh?: TriMeshData): ArchObjectProps {
  let baseOffset = 0;
  let topOffset = 0;
  if (mesh && mesh.positions.length > 0) {
    let minZ = Infinity;
    let maxZ = -Infinity;
    for (const p of mesh.positions) {
      if (Number.isFinite(p[2])) {
        minZ = Math.min(minZ, p[2]);
        maxZ = Math.max(maxZ, p[2]);
      }
    }
    if (Number.isFinite(minZ)) baseOffset = minZ;
    if (Number.isFinite(maxZ)) topOffset = maxZ;
  }
  const name = mesh?.name ?? "";
  const layer = mesh?.layer ?? "";
  const category = inferCategory(`${name} ${layer}`);
  return {
    category,
    level: "",
    baseOffset,
    topOffset,
    mark: "",
    phase: "New Construction",
    comments: "",
    materialId: inferMaterialId(category, name, layer),
  };
}

/* ===================================================================== */
/* Vector helpers                                                        */
/* ===================================================================== */

function subPt(a: Pt, b: Pt): Pt { return [a[0] - b[0], a[1] - b[1], a[2] - b[2]]; }
function addPt(a: Pt, b: Pt): Pt { return [a[0] + b[0], a[1] + b[1], a[2] + b[2]]; }
function scalePt(a: Pt, s: number): Pt { return [a[0] * s, a[1] * s, a[2] * s]; }
function dotPt(a: Pt, b: Pt): number { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
function crossPt(a: Pt, b: Pt): Pt {
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
}
function lengthPt(a: Pt): number { return Math.hypot(a[0], a[1], a[2]); }
function normalizePt(a: Pt, fallback: Pt): Pt {
  const len = lengthPt(a);
  return len > 1e-12 && Number.isFinite(len) ? scalePt(a, 1 / len) : [...fallback] as Pt;
}
function isFinitePt(p: Pt): boolean {
  return Number.isFinite(p[0]) && Number.isFinite(p[1]) && Number.isFinite(p[2]);
}
function copyPt(p: Pt): Pt { return [p[0], p[1], p[2]]; }

/** Spatial hash key: coincident (within 1e-4) vertices share a key. */
function spatialKey(p: Pt): string {
  return `${Math.round(p[0] * 1e4)},${Math.round(p[1] * 1e4)},${Math.round(p[2] * 1e4)}`;
}

function edgePairKey(a: Pt, b: Pt): string {
  const ka = spatialKey(a);
  const kb = spatialKey(b);
  return ka <= kb ? `${ka}|${kb}` : `${kb}|${ka}`;
}

/* ===================================================================== */
/* Mesh helpers                                                          */
/* ===================================================================== */

function cloneMesh(mesh: TriMeshData): TriMeshData {
  return {
    id: mesh.id,
    name: mesh.name,
    layer: mesh.layer,
    color: [mesh.color[0], mesh.color[1], mesh.color[2]],
    positions: mesh.positions.map(copyPt),
    normals: mesh.normals.map(copyPt),
    indices: [...mesh.indices],
    edges: mesh.edges.map(copyPt),
  };
}

function getTriangles(mesh: TriMeshData): [number, number, number][] {
  const tris: [number, number, number][] = [];
  if (mesh.indices.length >= 3) {
    for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
      const a = mesh.indices[i] as number;
      const b = mesh.indices[i + 1] as number;
      const c = mesh.indices[i + 2] as number;
      if (
        Number.isInteger(a) && Number.isInteger(b) && Number.isInteger(c) &&
        a >= 0 && b >= 0 && c >= 0 &&
        a < mesh.positions.length && b < mesh.positions.length && c < mesh.positions.length
      ) tris.push([a, b, c]);
    }
    return tris;
  }
  for (let i = 0; i + 2 < mesh.positions.length; i += 3) tris.push([i, i + 1, i + 2]);
  return tris;
}

function triPoints(mesh: TriMeshData, tri: [number, number, number]): [Pt, Pt, Pt] | null {
  const a = mesh.positions[tri[0]];
  const b = mesh.positions[tri[1]];
  const c = mesh.positions[tri[2]];
  if (!a || !b || !c) return null;
  return [a, b, c];
}

function triCross(a: Pt, b: Pt, c: Pt): Pt {
  return crossPt(subPt(b, a), subPt(c, a));
}

function triCentroid(a: Pt, b: Pt, c: Pt): Pt {
  return [(a[0] + b[0] + c[0]) / 3, (a[1] + b[1] + c[1]) / 3, (a[2] + b[2] + c[2]) / 3];
}

/** Per-vertex normals accumulated from incident triangles (browser-bridge style). */
function recomputeNormals(mesh: TriMeshData): void {
  if (mesh.positions.length === 0) {
    mesh.normals = [];
    return;
  }
  const accum: Pt[] = mesh.positions.map((): Pt => [0, 0, 0]);
  for (const tri of getTriangles(mesh)) {
    const pts = triPoints(mesh, tri);
    if (!pts) continue;
    const n = triCross(pts[0], pts[1], pts[2]);
    for (const idx of tri) {
      const slot = accum[idx];
      if (slot) { slot[0] += n[0]; slot[1] += n[1]; slot[2] += n[2]; }
    }
  }
  mesh.normals = accum.map((n) => normalizePt(n, [0, 0, 1]));
}

function appendTriangle(mesh: TriMeshData, a: Pt, b: Pt, c: Pt): void {
  const base = mesh.positions.length;
  mesh.positions.push(copyPt(a), copyPt(b), copyPt(c));
  mesh.normals.push([0, 0, 1], [0, 0, 1], [0, 0, 1]);
  mesh.indices.push(base, base + 1, base + 2);
}

/** Append quad a-b-c-d as triangles (a,b,c) and (a,c,d), with fresh vertices. */
function appendQuad(mesh: TriMeshData, a: Pt, b: Pt, c: Pt, d: Pt): void {
  appendTriangle(mesh, a, b, c);
  appendTriangle(mesh, a, c, d);
}

function appendEdgePair(edges: Pt[], a: Pt, b: Pt): void {
  edges.push(copyPt(a), copyPt(b));
}

function validSelectionTriangles(mesh: TriMeshData, sub: SubObjectSelection): Set<number> {
  const tris = getTriangles(mesh);
  const selected = new Set<number>();
  for (const idx of sub.triangleIndices) {
    if (Number.isInteger(idx) && idx >= 0 && idx < tris.length) selected.add(idx);
  }
  return selected;
}

interface DirectedEdge {
  a: Pt;
  b: Pt;
  aIdx: number;
  bIdx: number;
}

/** Directed edges used by exactly one selected triangle, in triangle order. */
function boundaryEdges(mesh: TriMeshData, selected: Set<number>): DirectedEdge[] {
  const tris = getTriangles(mesh);
  const byKey = new Map<string, { count: number; directed: DirectedEdge[] }>();
  const orderedKeys: string[] = [];
  for (const triIdx of [...selected].sort((x, y) => x - y)) {
    const pts = triPoints(mesh, tris[triIdx] as [number, number, number]);
    const tri = tris[triIdx] as [number, number, number];
    if (!pts) continue;
    for (let e = 0; e < 3; e += 1) {
      const aIdx = tri[e] as number;
      const bIdx = tri[(e + 1) % 3] as number;
      const a = pts[e] as Pt;
      const b = pts[(e + 1) % 3] as Pt;
      const key = edgePairKey(a, b);
      let entry = byKey.get(key);
      if (!entry) {
        entry = { count: 0, directed: [] };
        byKey.set(key, entry);
        orderedKeys.push(key);
      }
      entry.count += 1;
      entry.directed.push({ a: copyPt(a), b: copyPt(b), aIdx, bIdx });
    }
  }
  const boundary: DirectedEdge[] = [];
  for (const key of orderedKeys) {
    const entry = byKey.get(key);
    if (entry && entry.count === 1 && entry.directed[0]) boundary.push(entry.directed[0]);
  }
  return boundary;
}

/** Unordered spatial edge keys shared by >= 2 selected triangles (interior). */
function interiorEdgeKeys(mesh: TriMeshData, selected: Set<number>): Set<string> {
  const counts = new Map<string, number>();
  const tris = getTriangles(mesh);
  for (const triIdx of selected) {
    const pts = triPoints(mesh, tris[triIdx] as [number, number, number]);
    if (!pts) continue;
    for (let e = 0; e < 3; e += 1) {
      const key = edgePairKey(pts[e] as Pt, pts[(e + 1) % 3] as Pt);
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
  }
  const interior = new Set<string>();
  for (const [key, count] of counts) if (count >= 2) interior.add(key);
  return interior;
}

/**
 * Original wireframe edges with selected-face interior diagonals removed.
 * Boundary edges (the rim) and every non-selected edge are preserved.
 */
function preservedEdges(mesh: TriMeshData, selected: Set<number>): Pt[] {
  const kept: Pt[] = [];
  if (mesh.edges.length < 2) return kept;
  const removed = interiorEdgeKeys(mesh, selected);
  for (let i = 0; i + 1 < mesh.edges.length; i += 2) {
    const a = mesh.edges[i] as Pt;
    const b = mesh.edges[i + 1] as Pt;
    if (removed.has(edgePairKey(a, b))) continue;
    appendEdgePair(kept, a, b);
  }
  return kept;
}

/** Fallback wireframe: boundary edges + sharp (non-coplanar) feature edges. */
function buildFallbackEdges(mesh: TriMeshData): Pt[] {
  const tris = getTriangles(mesh);
  interface Seg { a: Pt; b: Pt; normals: Pt[] }
  const byKey = new Map<string, Seg>();
  for (const tri of tris) {
    const pts = triPoints(mesh, tri);
    if (!pts) continue;
    const n = normalizePt(triCross(pts[0], pts[1], pts[2]), [0, 0, 1]);
    for (let e = 0; e < 3; e += 1) {
      const a = pts[e] as Pt;
      const b = pts[(e + 1) % 3] as Pt;
      const key = edgePairKey(a, b);
      let seg = byKey.get(key);
      if (!seg) {
        seg = { a: copyPt(a), b: copyPt(b), normals: [] };
        byKey.set(key, seg);
      }
      seg.normals.push(n);
    }
  }
  const cosSharp = Math.cos((30 * Math.PI) / 180);
  const edges: Pt[] = [];
  for (const seg of byKey.values()) {
    const sharp = seg.normals.length >= 2 &&
      seg.normals.some((n, i) => i > 0 && dotPt(n, seg.normals[0] as Pt) < cosSharp);
    if (seg.normals.length === 1 || sharp) appendEdgePair(edges, seg.a, seg.b);
  }
  return edges;
}

function selectionNormal(mesh: TriMeshData, sub: SubObjectSelection): Pt {
  const sn = sub.normal;
  if (sn && isFinitePt(sn) && lengthPt(sn) > 1e-12) {
    return normalizePt([sn[0], sn[1], sn[2]], [0, 0, 1]);
  }
  const tris = getTriangles(mesh);
  const acc: Pt = [0, 0, 0];
  for (const idx of validSelectionTriangles(mesh, sub)) {
    const pts = triPoints(mesh, tris[idx] as [number, number, number]);
    if (!pts) continue;
    const n = triCross(pts[0], pts[1], pts[2]);
    acc[0] += n[0]; acc[1] += n[1]; acc[2] += n[2];
  }
  return normalizePt(acc, [0, 0, 1]);
}

/** Spatial keys of every vertex belonging to the selection (coincident-safe). */
function selectionVertexKeys(mesh: TriMeshData, sub: SubObjectSelection): Set<string> {
  const keys = new Set<string>();
  for (const idx of sub.vertexIndices) {
    const p = mesh.positions[idx];
    if (p && isFinitePt(p)) keys.add(spatialKey(p));
  }
  const tris = getTriangles(mesh);
  for (const idx of validSelectionTriangles(mesh, sub)) {
    const pts = triPoints(mesh, tris[idx] as [number, number, number]);
    if (!pts) continue;
    for (const p of pts) keys.add(spatialKey(p));
  }
  return keys;
}

/* ===================================================================== */
/* Sub-object selection                                                  */
/* ===================================================================== */

function faceEdges([a,b,c]: Pt[]) {
  // Do not weld across small gaps. Duplicate vertices on split seams still match.
  const key = (p: string, q: string) => p < q ? p+"|"+q : q+"|"+p;
  const x = a.join(","), y = b.join(","), z = c.join(",");
  return [key(x,y), key(y,z), key(z,x)];
}

/**
 * Flood-fill the coplanar face region containing `seedTriangleIndex`:
 * triangles sharing a complete spatial edge, with normals within `angleTolDeg`
 * of the seed normal and centroids on the seed plane (|(p-p0)·n| < 1e-3).
 */
export function extractCoplanarFaceRegion(
  mesh: TriMeshData,
  seedTriangleIndex: number,
  angleTolDeg: number = 5,
): SubObjectSelection | null {
  const tris = getTriangles(mesh);
  if (!Number.isInteger(seedTriangleIndex) || seedTriangleIndex < 0 || seedTriangleIndex >= tris.length) {
    return null;
  }
  const seedPts = triPoints(mesh, tris[seedTriangleIndex] as [number, number, number]);
  if (!seedPts) return null;
  const seedCross = triCross(seedPts[0], seedPts[1], seedPts[2]);
  if (lengthPt(seedCross) < 1e-12) return null;
  const seedNormal = normalizePt(seedCross, [0, 0, 1]);
  const seedPoint = seedPts[0];

  const tolDeg = Number.isFinite(angleTolDeg) && angleTolDeg >= 0 ? angleTolDeg : 5;
  const cosTol = Math.cos((tolDeg * Math.PI) / 180) - 1e-9;

  // Shared full edge, even across duplicated render vertices. Point contact is not adjacency.
  const byEdgeKey = new Map<string, number[]>();
  const triNormals: Pt[] = [];
  const triCentroids: Pt[] = [];
  tris.forEach((tri, triIdx) => {
    const pts = triPoints(mesh, tri);
    if (!pts) {
      triNormals.push([0, 0, 1]);
      triCentroids.push([0, 0, 0]);
      return;
    }
    triNormals.push(normalizePt(triCross(pts[0], pts[1], pts[2]), [0, 0, 1]));
    triCentroids.push(triCentroid(pts[0], pts[1], pts[2]));
    for (const key of faceEdges(pts)) {
      const list = byEdgeKey.get(key);
      if (list) list.push(triIdx);
      else byEdgeKey.set(key, [triIdx]);
    }
  });

  const visited = new Array<boolean>(tris.length).fill(false);
  const queue: number[] = [seedTriangleIndex];
  visited[seedTriangleIndex] = true;
  const region: number[] = [];
  for (let head = 0; head < queue.length; head += 1) {
    const current = queue[head] as number;
    region.push(current);
    const pts = triPoints(mesh, tris[current] as [number, number, number]);
    if (!pts) continue;
    const neighborSet = new Set<number>();
    for (const key of faceEdges(pts)) {
      for (const nb of byEdgeKey.get(key) ?? []) neighborSet.add(nb);
    }
    for (const nb of neighborSet) {
      if (visited[nb]) continue;
      const n = triNormals[nb] as Pt;
      if (dotPt(n, seedNormal) < cosTol) continue;
      const planeDist = Math.abs(dotPt(subPt(triCentroids[nb] as Pt, seedPoint), seedNormal));
      if (planeDist >= 1e-3) continue;
      visited[nb] = true;
      queue.push(nb);
    }
  }

  let area = 0;
  const normalAcc: Pt = [0, 0, 0];
  const centroidAcc: Pt = [0, 0, 0];
  const vertexSet = new Set<number>();
  for (const triIdx of region) {
    const tri = tris[triIdx] as [number, number, number];
    const pts = triPoints(mesh, tri);
    if (!pts) continue;
    const cross = triCross(pts[0], pts[1], pts[2]);
    const triArea = lengthPt(cross) / 2;
    area += triArea;
    normalAcc[0] += cross[0]; normalAcc[1] += cross[1]; normalAcc[2] += cross[2];
    const c = triCentroid(pts[0], pts[1], pts[2]);
    centroidAcc[0] += c[0] * triArea; centroidAcc[1] += c[1] * triArea; centroidAcc[2] += c[2] * triArea;
    for (const vi of tri) vertexSet.add(vi);
  }
  if (area < 1e-12) return null;

  return {
    meshId: mesh.id,
    kind: "face",
    triangleIndices: [...region].sort((a, b) => a - b),
    vertexIndices: [...vertexSet].sort((a, b) => a - b),
    normal: normalizePt(normalAcc, seedNormal),
    centroid: scalePt(centroidAcc, 1 / area),
    area,
  };
}

function closestPointOnSegment(p: Pt, a: Pt, b: Pt): { point: Pt; distance: number } {
  const ab = subPt(b, a);
  const lenSq = dotPt(ab, ab);
  const t = lenSq > 1e-24 ? Math.min(1, Math.max(0, dotPt(subPt(p, a), ab) / lenSq)) : 0;
  const point = addPt(a, scalePt(ab, t));
  return { point, distance: lengthPt(subPt(p, point)) };
}

/**
 * Nearest wireframe edge segment to `hitPoint` (within a bbox-relative
 * tolerance). Falls back to triangle edges when `mesh.edges` is empty.
 */
export function extractEdgeSubObject(
  mesh: TriMeshData,
  hitPoint: [number, number, number],
): SubObjectSelection | null {
  if (!isFinitePt(hitPoint)) return null;

  const segments: [Pt, Pt][] = [];
  if (mesh.edges.length >= 2) {
    for (let i = 0; i + 1 < mesh.edges.length; i += 2) {
      const a = mesh.edges[i];
      const b = mesh.edges[i + 1];
      if (a && b) segments.push([a, b]);
    }
  }
  if (segments.length === 0) {
    const seen = new Set<string>();
    for (const tri of getTriangles(mesh)) {
      const pts = triPoints(mesh, tri);
      if (!pts) continue;
      for (let e = 0; e < 3; e += 1) {
        const a = pts[e] as Pt;
        const b = pts[(e + 1) % 3] as Pt;
        const key = edgePairKey(a, b);
        if (seen.has(key)) continue;
        seen.add(key);
        segments.push([copyPt(a), copyPt(b)]);
      }
    }
  }
  if (segments.length === 0) return null;

  // Bbox-relative pick tolerance (~2% of the diagonal, min clamp).
  let diag = 0;
  if (mesh.positions.length > 0) {
    const min: Pt = [Infinity, Infinity, Infinity];
    const max: Pt = [-Infinity, -Infinity, -Infinity];
    for (const p of mesh.positions) {
      for (let axis = 0; axis < 3; axis += 1) {
        const v = p[axis] as number;
        if (v < (min[axis] as number)) min[axis] = v;
        if (v > (max[axis] as number)) max[axis] = v;
      }
    }
    diag = lengthPt(subPt(max, min));
  }
  const tolerance = Math.max(1e-3, diag * 0.02);

  let best: [Pt, Pt] | null = null;
  let bestDistance = Infinity;
  for (const seg of segments) {
    const { distance } = closestPointOnSegment(hitPoint, seg[0], seg[1]);
    if (distance < bestDistance) {
      bestDistance = distance;
      best = seg;
    }
  }
  if (!best || bestDistance > tolerance) return null;

  const a = copyPt(best[0]);
  const b = copyPt(best[1]);
  const keyA = spatialKey(a);
  const keyB = spatialKey(b);
  const vertexIndices: number[] = [];
  mesh.positions.forEach((p, idx) => {
    const key = spatialKey(p);
    if (key === keyA || key === keyB) vertexIndices.push(idx);
  });

  const tris = getTriangles(mesh);
  const triangleIndices: number[] = [];
  const normalAcc: Pt = [0, 0, 0];
  tris.forEach((tri, triIdx) => {
    const pts = triPoints(mesh, tri);
    if (!pts) return;
    const keys = pts.map(spatialKey);
    if (keys.includes(keyA) && keys.includes(keyB)) {
      triangleIndices.push(triIdx);
      const n = triCross(pts[0], pts[1], pts[2]);
      normalAcc[0] += n[0]; normalAcc[1] += n[1]; normalAcc[2] += n[2];
    }
  });

  let normal = normalizePt(normalAcc, [0, 0, 0]);
  if (lengthPt(normalAcc) < 1e-12) {
    const dir = normalizePt(subPt(b, a), [1, 0, 0]);
    const helper: Pt = Math.abs(dir[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
    normal = normalizePt(crossPt(dir, helper), [0, 0, 1]);
  }

  return {
    meshId: mesh.id,
    kind: "edge",
    triangleIndices,
    vertexIndices,
    normal,
    centroid: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2],
    area: 0,
    edgeSegment: [copyPt(a), copyPt(b)],
  };
}

/* ===================================================================== */
/* Sub-object edits (all pure: the input mesh is never mutated)          */
/* ===================================================================== */

/**
 * Move every vertex spatially coincident with the selection by `delta`,
 * stretching adjacent faces cleanly. Wireframe points follow their vertices.
 */
export function moveSubObjectLocal(
  mesh: TriMeshData,
  sub: SubObjectSelection,
  delta: [number, number, number],
): TriMeshData {
  const result = cloneMesh(mesh);
  if (!isFinitePt(delta)) return result;
  const keys = selectionVertexKeys(mesh, sub);
  if (keys.size === 0) return result;
  result.positions = result.positions.map((p) =>
    keys.has(spatialKey(p)) ? addPt(p, delta) : copyPt(p));
  result.edges = result.edges.map((p) =>
    keys.has(spatialKey(p)) ? addPt(p, delta) : copyPt(p));
  recomputeNormals(result);
  return result;
}

/** Recognize a closed envelope once, not on every pointer event. */
export function preparePushPull(mesh: TriMeshData, sub: SubObjectSelection, extrudeWalls: boolean) {
  const resize = preparePushPullBox(mesh, sub) ?? preparePushPullPrism(mesh, sub);
  if (resize) return { verified: true, evaluate: resize };
  const guard = !extrudeWalls && sub.kind === "face" ? prepareExtendGuard(mesh, sub) : undefined;
  return {
    verified: false,
    evaluate(distance: number) {
      guard?.(distance);
      return pushPullRegion(mesh, sub, distance, extrudeWalls);
    },
  };
}

export function pushPullFaceLocal(
  mesh: TriMeshData, sub: SubObjectSelection, distance: number, extrudeWalls = true,
): TriMeshData {
  if (!Number.isFinite(distance) || distance === 0) return cloneMesh(mesh);
  return preparePushPull(mesh, sub, extrudeWalls).evaluate(distance);
}

// Extend moves all coincident render vertices, not just the selected indices.
// Every moved vertex must have one connected fan, and a partially moved
// adjoining triangle must not collapse or turn over during a planar slide.
function prepareExtendGuard(mesh: TriMeshData, sub: SubObjectSelection) {
  const selected = selectionVertexKeys(mesh, sub);
  const normal = selectionNormal(mesh, sub), reverse = scalePt(normal,-1);
  let min = -Infinity, max = Infinity;
  // moveSubObjectLocal uses rounded coordinates. Refuse an ambiguous weld.
  const exact = new Map<string,string>();
  for (const p of mesh.positions) {
    const k = spatialKey(p);
    if (!selected.has(k)) continue;
    const value = p.join(",");
    if (exact.has(k) && exact.get(k) !== value) throw new Error("Cannot extend across a small gap.");
    exact.set(k,value);
  }
  const fans = new Map<string, Map<string, string[]>>();
  for (const tri of getTriangles(mesh)) {
    const pts = triPoints(mesh, tri);
    if (!pts) continue;
    const keys = pts.map(spatialKey), moves = keys.map(k=>selected.has(k));
    const moved = Number(moves[0])+Number(moves[1])+Number(moves[2]);
    if (moved === 1 || moved === 2) {
      const apex = moves.indexOf(moved === 1);
      const limit = incidentFaceSlideLimit(pts[apex],pts[(apex+1)%3],pts[(apex+2)%3],moved===1 ? normal : reverse);
      if (limit !== undefined) {
        if (limit < 0) min = Math.max(min,limit);
        else max = Math.min(max,limit);
      }
    }
    for (let i=0; i<3; i++) {
      if (!moves[i]) continue;
      const k = keys[i];
      let fan = fans.get(k);
      if (!fan) fans.set(k, fan = new Map());
      const a = pts[(i+1)%3].join(","), b = pts[(i+2)%3].join(",");
      for (const [from,to] of [[a,b],[b,a]]) {
        const list = fan.get(from);
        if (list) list.push(to);
        else fan.set(from,[to]);
      }
    }
  }
  for (const fan of fans.values()) {
    const stack = [fan.keys().next().value!];
    while (stack.length) {
      const k = stack.pop()!;
      const neighbors = fan.get(k);
      if (!neighbors) continue;
      fan.delete(k);
      for (const n of neighbors) stack.push(n);
    }
    if (fan.size) throw new Error("Cannot extend across a point contact. Separate the touching panels first.");
  }
  return (distance: number) => {
    if (distance <= min || distance >= max) throw new Error("Cannot extend this far: an adjoining face would fold.");
  };
}

/** General mesh behavior is not an envelope proof. Keep the folded-rim guard. */
function pushPullRegion(
  mesh: TriMeshData, sub: SubObjectSelection, distance: number, extrudeWalls: boolean,
): TriMeshData {
  const normal = selectionNormal(mesh, sub);
  if (!extrudeWalls) {
    return moveSubObjectLocal(mesh, sub, scalePt(normal, distance));
  }

  const selected = validSelectionTriangles(mesh, sub);
  if (selected.size === 0) return cloneMesh(mesh);
  const offset = scalePt(normal, distance);
  const boundary = boundaryEdges(mesh, selected);
  const tris = getTriangles(mesh);

  if (distance < 0 && sub.kind === "face" && foldsEntireRim(mesh, tris, selected, boundary, offset)) {
    throw new Error("Cannot safely push inward: new walls would overlap existing faces.");
  }

  const result = cloneMesh(mesh);
  const keptEdges = preservedEdges(mesh, selected);
  result.indices = [];
  tris.forEach((tri, triIdx) => {
    if (!selected.has(triIdx)) result.indices.push(tri[0], tri[1], tri[2]);
  });
  result.normals = mesh.normals.map(copyPt);

  // Offset copy of the selected face (same winding).
  for (const triIdx of [...selected].sort((a, b) => a - b)) {
    const pts = triPoints(mesh, tris[triIdx] as [number, number, number]);
    if (!pts) continue;
    appendTriangle(result, addPt(pts[0], offset), addPt(pts[1], offset), addPt(pts[2], offset));
  }
  // Side-wall quads: original boundary edge -> offset boundary edge.
  for (const edge of boundary) {
    appendQuad(result, edge.a, edge.b, addPt(edge.b, offset), addPt(edge.a, offset));
  }

  if (mesh.edges.length >= 2) {
    result.edges = keptEdges;
    const seenVertex = new Set<string>();
    for (const edge of boundary) {
      appendEdgePair(result.edges, addPt(edge.a, offset), addPt(edge.b, offset));
      for (const p of [edge.a, edge.b]) {
        const key = spatialKey(p);
        if (!seenVertex.has(key)) {
          seenVertex.add(key);
          appendEdgePair(result.edges, p, addPt(p, offset));
        }
      }
    }
  } else {
    result.edges = buildFallbackEdges(result);
  }

  recomputeNormals(result);
  return result;
}

/**
 * Inset the selected face toward its centroid by `insetRatio` (0..~1):
 * the face shrinks homothetically and the surrounding bevel quads fill the
 * annulus between the original boundary and the inset boundary (same plane,
 * so the surface stays watertight with a crisp inset loop in the wireframe).
 */
export function insetFaceLocal(
  mesh: TriMeshData,
  sub: SubObjectSelection,
  insetRatio: number = 0.2,
): TriMeshData {
  const selected = validSelectionTriangles(mesh, sub);
  if (selected.size === 0) return cloneMesh(mesh);
  const ratio = Number.isFinite(insetRatio)
    ? Math.min(0.95, Math.max(0, insetRatio))
    : 0.2;
  if (ratio === 0) return cloneMesh(mesh);

  let centroid: Pt;
  if (sub.centroid && isFinitePt(sub.centroid) && lengthPt(sub.centroid) > 0) {
    centroid = copyPt(sub.centroid);
  } else {
    // Recompute the area-weighted centroid of the selected triangles.
    const tris0 = getTriangles(mesh);
    const acc: Pt = [0, 0, 0];
    let total = 0;
    for (const idx of selected) {
      const pts = triPoints(mesh, tris0[idx] as [number, number, number]);
      if (!pts) continue;
      const a = lengthPt(triCross(pts[0], pts[1], pts[2])) / 2;
      const c = triCentroid(pts[0], pts[1], pts[2]);
      acc[0] += c[0] * a; acc[1] += c[1] * a; acc[2] += c[2] * a;
      total += a;
    }
    centroid = total > 1e-12 ? scalePt(acc, 1 / total) : [0, 0, 0];
  }
  const insetPt = (p: Pt): Pt => addPt(p, scalePt(subPt(centroid, p), ratio));

  const boundary = boundaryEdges(mesh, selected);
  const tris = getTriangles(mesh);
  const result = cloneMesh(mesh);
  const keptEdges = preservedEdges(mesh, selected);
  result.indices = [];
  tris.forEach((tri, triIdx) => {
    if (!selected.has(triIdx)) result.indices.push(tri[0], tri[1], tri[2]);
  });
  result.normals = mesh.normals.map(copyPt);

  // Shrunken face (same winding / triangulation).
  for (const triIdx of [...selected].sort((a, b) => a - b)) {
    const pts = triPoints(mesh, tris[triIdx] as [number, number, number]);
    if (!pts) continue;
    appendTriangle(result, insetPt(pts[0]), insetPt(pts[1]), insetPt(pts[2]));
  }
  // Bevel frame between original boundary and inset boundary.
  for (const edge of boundary) {
    appendQuad(result, edge.a, edge.b, insetPt(edge.b), insetPt(edge.a));
  }

  if (mesh.edges.length >= 2) {
    result.edges = keptEdges;
    const seenVertex = new Set<string>();
    for (const edge of boundary) {
      appendEdgePair(result.edges, insetPt(edge.a), insetPt(edge.b));
      for (const p of [edge.a, edge.b]) {
        const key = spatialKey(p);
        if (!seenVertex.has(key)) {
          seenVertex.add(key);
          appendEdgePair(result.edges, p, insetPt(p));
        }
      }
    }
  } else {
    result.edges = buildFallbackEdges(result);
  }

  recomputeNormals(result);
  return result;
}

/** Remove the selected triangles cleanly (architectural openings / holes). */
export function deleteSubObjectFaceLocal(
  mesh: TriMeshData,
  sub: SubObjectSelection,
): TriMeshData {
  const selected = validSelectionTriangles(mesh, sub);
  const result = cloneMesh(mesh);
  if (selected.size === 0) return result;
  const tris = getTriangles(mesh);
  result.indices = [];
  tris.forEach((tri, triIdx) => {
    if (!selected.has(triIdx)) result.indices.push(tri[0], tri[1], tri[2]);
  });
  if (mesh.edges.length >= 2) result.edges = preservedEdges(mesh, selected);
  recomputeNormals(result);
  return result;
}

/**
 * Scale the mesh around its base-center (bbox centre in X/Y, minimum Z as
 * the base) to exact target width / depth / height, then shift the new
 * minimum Z to `baseElevation` when provided. Dimensions are in model units.
 */
export function resizeMeshToDimensions(
  mesh: TriMeshData,
  dims: { width?: number; depth?: number; height?: number; baseElevation?: number },
): TriMeshData {
  const result = cloneMesh(mesh);
  if (!mesh || !Array.isArray(mesh.positions) || mesh.positions.length === 0) return result;

  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  for (const p of mesh.positions) {
    if (!Array.isArray(p) || p.length < 3) continue;
    for (let axis = 0; axis < 3; axis += 1) {
      const v = p[axis] as number;
      if (!Number.isFinite(v)) continue;
      if (v < (min[axis] as number)) min[axis] = v;
      if (v > (max[axis] as number)) max[axis] = v;
    }
  }
  if (!min.every(Number.isFinite) || !max.every(Number.isFinite)) return result;
  const size: Pt = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
  const centerX = (min[0] + max[0]) / 2;
  const centerY = (min[1] + max[1]) / 2;
  const baseZ = min[2];

  const factorFor = (target: number | undefined, old: number): number => {
    if (target === undefined || !Number.isFinite(target) || target <= 0) return 1;
    if (!Number.isFinite(old) || old <= 1e-12) return 1;
    return target / old;
  };
  const fx = factorFor(dims.width, size[0]);
  const fy = factorFor(dims.depth, size[1]);
  const fz = factorFor(dims.height, size[2]);

  const shiftZ = dims.baseElevation !== undefined && Number.isFinite(dims.baseElevation)
    ? dims.baseElevation - baseZ
    : 0;

  const transform = (p: Pt): Pt => [
    centerX + (p[0] - centerX) * fx,
    centerY + (p[1] - centerY) * fy,
    shiftZ + baseZ + (p[2] - baseZ) * fz,
  ];

  result.positions = mesh.positions.map(transform);
  result.edges = mesh.edges.map(transform);
  recomputeNormals(result);
  return result;
}

/* ===================================================================== */
/* Curve transform (Move / Copy source geometry / Rotate / Scale /       */
/* Mirror / Gumball drag for selected curves)                            */
/* ===================================================================== */

export interface CurveTransformOptions {
  translate?: [number, number, number];
  rotateDeg?: [number, number, number];
  scale?: [number, number, number];
  pivot?: [number, number, number];
  mirrorNormal?: [number, number, number];
}

function finiteTriple(v: [number, number, number] | undefined, fallback: Pt): Pt {
  if (!v || !isFinitePt(v)) return [...fallback] as Pt;
  return [v[0], v[1], v[2]];
}

/**
 * Pure curve transform: mirror about the plane through `pivot` with
 * `mirrorNormal` (if given), then scale about `pivot`, then rotate about
 * `pivot` (Euler degrees, X then Y then Z), then translate. The input curve
 * is never mutated; id/name/layer/color/kind/closed are preserved (copied).
 * Non-finite option components fall back to identity for that part.
 */
export function transformCurveLocal(curve: CurveData, opts: CurveTransformOptions): CurveData {
  const safeOpts: CurveTransformOptions = (opts && typeof opts === "object") ? opts : {};
  const translate = finiteTriple(safeOpts.translate, [0, 0, 0]);
  const rotateDeg = finiteTriple(safeOpts.rotateDeg, [0, 0, 0]);
  const scale = safeOpts.scale && isFinitePt(safeOpts.scale) ? [safeOpts.scale[0], safeOpts.scale[1], safeOpts.scale[2]] as Pt : [1, 1, 1] as Pt;

  // Default pivot: bounding-box centre of the curve (origin when empty).
  let pivot: Pt = [0, 0, 0];
  if (safeOpts.pivot && isFinitePt(safeOpts.pivot)) {
    pivot = [safeOpts.pivot[0], safeOpts.pivot[1], safeOpts.pivot[2]];
  } else if (curve.points.length > 0) {
    const min: Pt = [Infinity, Infinity, Infinity];
    const max: Pt = [-Infinity, -Infinity, -Infinity];
    let hasFinite = false;
    for (const p of curve.points) {
      if (!Number.isFinite(p.x) || !Number.isFinite(p.y) || !Number.isFinite(p.z)) continue;
      hasFinite = true;
      if (p.x < min[0]) min[0] = p.x;
      if (p.y < min[1]) min[1] = p.y;
      if (p.z < min[2]) min[2] = p.z;
      if (p.x > max[0]) max[0] = p.x;
      if (p.y > max[1]) max[1] = p.y;
      if (p.z > max[2]) max[2] = p.z;
    }
    if (hasFinite && min.every(Number.isFinite) && max.every(Number.isFinite)) {
      pivot = [
        (min[0] + max[0]) / 2,
        (min[1] + max[1]) / 2,
        (min[2] + max[2]) / 2,
      ];
    }
  }

  const mirrorN: Pt | null =
    safeOpts.mirrorNormal && isFinitePt(safeOpts.mirrorNormal) && lengthPt(safeOpts.mirrorNormal) > 1e-12
      ? normalizePt([safeOpts.mirrorNormal[0], safeOpts.mirrorNormal[1], safeOpts.mirrorNormal[2]], [0, 0, 1])
      : null;

  const radX = (rotateDeg[0] * Math.PI) / 180;
  const radY = (rotateDeg[1] * Math.PI) / 180;
  const radZ = (rotateDeg[2] * Math.PI) / 180;
  const cosX = Math.cos(radX); const sinX = Math.sin(radX);
  const cosY = Math.cos(radY); const sinY = Math.sin(radY);
  const cosZ = Math.cos(radZ); const sinZ = Math.sin(radZ);

  const points = curve.points.map((p) => {
    if (!Number.isFinite(p.x) || !Number.isFinite(p.y) || !Number.isFinite(p.z)) return { x: p.x, y: p.y, z: p.z };
    let pt: Pt = [p.x, p.y, p.z];
    // Mirror across plane (pivot, mirrorN): p' = p - 2 * ((p-pivot)·n) * n
    if (mirrorN) {
      const d = dotPt(subPt(pt, pivot), mirrorN);
      pt = subPt(pt, scalePt(mirrorN, 2 * d));
    }
    // Scale about pivot (per-axis).
    pt = [
      pivot[0] + (pt[0] - pivot[0]) * scale[0],
      pivot[1] + (pt[1] - pivot[1]) * scale[1],
      pivot[2] + (pt[2] - pivot[2]) * scale[2],
    ];
    // Rotate about pivot: X, then Y, then Z.
    let x = pt[0] - pivot[0]; let y = pt[1] - pivot[1]; let z = pt[2] - pivot[2];
    let ny = y * cosX - z * sinX; let nz = y * sinX + z * cosX; y = ny; z = nz;
    let nx = x * cosY + z * sinY; nz = -x * sinY + z * cosY; x = nx; z = nz;
    nx = x * cosZ - y * sinZ; ny = x * sinZ + y * cosZ; x = nx; y = ny;
    pt = [pivot[0] + x, pivot[1] + y, pivot[2] + z];
    // Translate.
    pt = addPt(pt, translate);
    return { x: pt[0], y: pt[1], z: pt[2] };
  });

  return {
    id: curve.id,
    name: curve.name,
    layer: curve.layer,
    color: curve.color ? [curve.color[0], curve.color[1], curve.color[2]] : undefined,
    points,
    closed: curve.closed,
    kind: curve.kind,
  };
}
