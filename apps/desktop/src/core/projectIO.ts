import { readBlueprintClusters } from "./blueprint/blueprintClusters";
import {readScene} from "../scenes/model";
import { readPhotometry } from "../render/photometry";
import {
  CANONICAL_PROJECT_SCHEMA_VERSION, MIXED_CANONICAL_PROJECT_SCHEMA_VERSION, REFERENCED_CANONICAL_PROJECT_SCHEMA_VERSION,
} from "./canonicalProjectSchema";
import { checkExactProjectKeys, checkRetainedDxfProjectKeys } from "./exactProjectKeys";
import { isCertifiedRetainedDxf } from "../cad/retainedDxfSeal";
import { readRetainedDxfAssets, type RetainedDxfAssets } from "../cad/retainedDxfArchive";
import { CANONICAL_CACHE_OWNER, canonicalEnvelope, mixedCanonicalEnvelope } from "../app/rhino/canonicalArchive";
import type { CanonicalBody } from "../api/canonicalKernel";
import { exactEnvelope, type ExactBox } from "../app/rhino/canonicalArchive";
import { readBakeSource } from "./blueprint/bakeOwnership";
import {readNativeWallControlsV1} from "./blueprint/nativeWallControlMetadataV1";
/*
 * Q-16B: Full `.tomo3d.json` v2 project save/load.
 *
 * A project file is a versioned, self-contained snapshot of the whole
 * TOMO3D document: scene meshes/curves, layers, the Blueprint
 * graph, drafting annotations, the layout sheet, named views, the
 * construction plane, scene lights, display mode and Rhino options.
 *
 * `serializeTomo3DProject` sanitizes every number (NaN/Infinity
 * become 0) and fills defaults for ordinary v2 projects. Exact bodies
 * use v3 (one) or v4 (multiple); never fall back to an empty v2
 * file. `deserializeTomo3DProject` never throws: it accepts both
 * v2 project files and legacy v1 `.blueprint.json` files (a bare
 * BlueprintGraph, or a `{ schemaVersion: 1, blueprint, ... }`
 * wrapper), migrating the latter to the v2 shape, and reports
 * `{ ok: false, error }` for anything else.
 *
 * This module is loaded lazily (`import("./core/projectIO")`) from
 * App.tsx so the entry chunk stays small.
 */
import type {
  BlueprintGraph,
  CurveData,
  CurveKind,
  DisplayMode,
  NodeInstance,
  RhinoOptionsState,
  TriMeshData,
  Vec3,
  Wire,
} from "../types/blueprint";
import { projectHistoryLinks } from "./projectHistory";
import { restoreProjectColors } from "./projectColors";
import { projectArchProps, validateBlockMembers } from "./projectRelations";
import type { ArchObjectProps } from "../types/blueprint";
import { trimLayerOwners } from "../app/layerMasks";
import type { LayerState } from "../app/types";
import { dotPt, isCPlaneState, type CPlaneState } from "../viewport/cplane";
import { validBook } from "../sheets/model";
import type { DraftingAnnotation, LayoutSheet } from "../viewport/drafting";
import {sanitizeDimensionStyle,isDimensionChainGeometry} from "../viewport/dimensionStyle";
import type { SceneLight, SceneLightKind } from "./sceneLightModel";
import {readSkyEnvironment,type SkyEnvironment} from "../render/weather";
import type { SunStudyState } from "../rhino/sunStudy";
import type { SavedLayerState } from "../rhino/layerStates";
import { sanitizeReferenceImages } from "./referenceImage";
import type { ReferenceImage } from "./referenceImage";
import { readSoftCreases } from "./geometry/subdSoftCrease";
import type { SubDCage } from "./geometry/subd";

// Keep the v2 schema for ordinary projects; old clients may reject the new app tag. Older readers
// must reject exact documents rather than editing only their display cache.
export const TOMO3D_PROJECT_SCHEMA_VERSION = 2;
export const EXACT_PROJECT_SCHEMA_VERSION = 3;
export const MULTI_EXACT_PROJECT_SCHEMA_VERSION = 4;
export { CANONICAL_PROJECT_SCHEMA_VERSION, MIXED_CANONICAL_PROJECT_SCHEMA_VERSION, REFERENCED_CANONICAL_PROJECT_SCHEMA_VERSION };
// Older readers must refuse instead of silently losing reference linework.
export const RETAINED_DXF_PROJECT_SCHEMA_VERSION = 6;
function exactSchema(value: unknown) {
  return value===EXACT_PROJECT_SCHEMA_VERSION || value===MULTI_EXACT_PROJECT_SCHEMA_VERSION;
}
export const TOMO3D_PROJECT_APP = "TOMO3D";
export const TOMO3D_PROJECT_EXTENSION = ".tomo3d.json";
/** Legacy headers are accepted on read only. Never rewrite arbitrary user data. */
export function isTomo3DProjectApp(app: unknown): boolean {
  return app === TOMO3D_PROJECT_APP || app === "OpenRhino-RS";
}

/* ------------------------------------------------------------------ */
/* Structural stand-ins (identical shapes to the UI-owned types, kept */
/* local so this module needs no runtime imports at all).             */
/* ------------------------------------------------------------------ */

/** Matches `BlueprintCommentGroup` in components/BlueprintCanvas. */
export interface Tomo3DCommentGroup {
  id: string;
  label: string;
  nodeIds: string[];
  x: number;
  y: number;
  width: number;
  height: number;
  color: string;
}

/** Matches `NamedViewBookmark` in components/NamedViewsPopover. */
export interface RenderViewSettings {
  mm:number; vertical:boolean; ev:number; altitude:number; azimuth:number;
  aperture:number; focus:number; sky:string; visible:boolean; shadowsEnabled?:boolean; sunSource?:import("../render/environmentSync").RenderSunSource;
}

function readRenderView(v:unknown):RenderViewSettings|undefined {
  if(!isRecord(v))return;
  const {mm,vertical,ev,altitude,azimuth,aperture,focus,sky,visible,shadowsEnabled,sunSource}=v;
  const within=(n:unknown,lo:number,hi:number):n is number=>typeof n==="number"&&n>=lo&&n<=hi;
  if(within(mm,1,2000)&&within(ev,-3,3)&&within(altitude,-90,90)&&within(azimuth,-180,180)&&
    within(aperture,0,80)&&within(focus,.5,100)&&typeof sky==="string"&&/^[a-z0-9_]*$/.test(sky)&&
    typeof vertical==="boolean"&&typeof visible==="boolean"&&(shadowsEnabled===undefined||typeof shadowsEnabled==="boolean")&&(sunSource===undefined||sunSource==="viewport"||sunSource==="manual"||sunSource==="physical"||sunSource==="option"))
    return {mm,vertical,ev,altitude,azimuth,aperture,focus,sky,visible,...shadowsEnabled!==undefined?{shadowsEnabled}: {},...sunSource!==undefined?{sunSource}: {}};
}

export interface Tomo3DNamedView {
  scene?:import("../scenes/model").SceneData;
  render?:RenderViewSettings;
  id: string;
  name: string;
  position: [number, number, number];
  target: [number, number, number];
  createdAt: number;
}

/** Matches `ObjectGroup` in App.tsx (ids + memberIds alias for compatibility). */
export interface Tomo3DObjectGroup {
  name: string;
  ids: string[];
  memberIds?: string[];
}

/** Matches `BlockDef` in App.tsx. */
export interface Tomo3DBlockDef {
  name: string;
  basePoint: [number, number, number];
  meshes: TriMeshData[];
  curves: CurveData[];
}

/** Matches `BlockInstance` in App.tsx (id/instanceId both written). */
export interface Tomo3DBlockInstance {
  id: string;
  instanceId?: string;
  blockName: string;
  insertion: [number, number, number];
  scale: number;
  angleDeg: number;
  objectIds: string[];
  memberIds?: string[];
}

/** Saved edit cage keyed by the retained scene mesh ID. */
export interface Tomo3DSubDCage { meshId: string; cage: SubDCage }

export interface Tomo3DProjectFile {
  exactBodies?: ExactBox[];
  canonicalBodies?: CanonicalBody[];
  canonicalDisplayIds?: string[];
  cadLineReferences?: RetainedDxfAssets;
  schemaVersion: 2 | 3 | 4 | 5 | 6 | 8 | 9;
  app: "TOMO3D";
  savedAt: string;
  name: string;
  meshes: TriMeshData[];
  curves: CurveData[];
  layers: LayerState[];
  activeLayer: string;
  blueprint: BlueprintGraph;
  commentGroups?: Tomo3DCommentGroup[];
  annotations?: DraftingAnnotation[];
  layoutSheet?: LayoutSheet;
  namedViews?: Tomo3DNamedView[];
  cplane?: CPlaneState;
  lights?: SceneLight[];
  displayMode?: DisplayMode;
  options?: RhinoOptionsState;
  archPropsMap?: Record<string, ArchObjectProps>;
  historyLinks?: [string,string][];
  groups?: Tomo3DObjectGroup[];
  blocks?: Tomo3DBlockDef[];
  blockInstances?: Tomo3DBlockInstance[];
  sunStudy?: SunStudyState;
  environment?:SkyEnvironment;
  layerStates?: SavedLayerState[];
  referenceImages?: ReferenceImage[];
  hiddenMeshIds?: string[];
  hiddenCurveIds?: string[];
  lockedMeshIds?: string[];
  lockedCurveIds?: string[];
  subdCages?: Tomo3DSubDCage[];
}

/** Loose input accepted by the serializer (every field optional). */
export interface Tomo3DProjectState {
  exactBodies?: ExactBox[];
  canonicalBodies?: CanonicalBody[];
  canonicalDisplayIds?: string[];
  cadLineReferences?: RetainedDxfAssets;
  name?: string;
  savedAt?: string;
  meshes?: TriMeshData[];
  curves?: CurveData[];
  layers?: LayerState[];
  activeLayer?: string;
  blueprint?: BlueprintGraph;
  commentGroups?: Tomo3DCommentGroup[];
  annotations?: DraftingAnnotation[];
  layoutSheet?: LayoutSheet;
  namedViews?: Tomo3DNamedView[];
  cplane?: CPlaneState;
  lights?: SceneLight[];
  displayMode?: DisplayMode;
  options?: RhinoOptionsState;
  archPropsMap?: Record<string, ArchObjectProps>;
  historyLinks?: [string,string][];
  groups?: Tomo3DObjectGroup[];
  blocks?: Tomo3DBlockDef[];
  blockInstances?: Tomo3DBlockInstance[];
  sunStudy?: SunStudyState;
  environment?:SkyEnvironment;
  layerStates?: SavedLayerState[];
  referenceImages?: ReferenceImage[];
  hiddenMeshIds?: string[];
  hiddenCurveIds?: string[];
  lockedMeshIds?: string[];
  lockedCurveIds?: string[];
  subdCages?: Tomo3DSubDCage[];
}

export type Tomo3DDeserializeResult =
  | { ok: true; project: Tomo3DProjectFile; migratedFromV1: boolean; standaloneBlueprint?: true }
  | { ok: false; error: string };

/* ------------------------------------------------------------------ */
/* small helpers                                                       */
/* ------------------------------------------------------------------ */

type Vec3Tuple = [number, number, number];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function finiteOr(value: unknown, fallback = 0): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function sanitizeString(value: unknown, fallback = ""): string {
  return typeof value === "string" ? value : fallback;
}

function nonEmptyString(value: unknown): string | null {
  return typeof value === "string" && value.trim().length > 0 ? value : null;
}

/** Numbers that are NaN/Infinity become 0; cycles become null. */
function sanitizeGeneric(value: unknown, seen: WeakSet<object>): unknown {
  if (typeof value === "number") return Number.isFinite(value) ? value : 0;
  if (typeof value === "string" || typeof value === "boolean" || value === null) return value;
  if (typeof value === "bigint") {
    const n = Number(value);
    return Number.isFinite(n) ? n : 0;
  }
  if (value === undefined) return undefined;
  if (typeof value !== "object") return undefined;
  if (value instanceof Date) {
    const t = value.getTime();
    return Number.isFinite(t) ? value.toISOString() : null;
  }
  if (seen.has(value)) return null;
  seen.add(value);
  try {
    if (Array.isArray(value)) {
      return value.map((item) => {
        const clean = sanitizeGeneric(item, seen);
        return clean === undefined ? null : clean;
      });
    }
    const out: Record<string, unknown> = {};
    for (const [key, entry] of Object.entries(value as Record<string, unknown>)) {
      const clean = sanitizeGeneric(entry, seen);
      if (clean !== undefined) out[key] = clean;
    }
    return out;
  } finally {
    seen.delete(value);
  }
}

function toVec3Tuple(value: unknown, fallback: Vec3Tuple): Vec3Tuple {
  if (Array.isArray(value)) {
    return [
      finiteOr(value[0], fallback[0]),
      finiteOr(value[1], fallback[1]),
      finiteOr(value[2], fallback[2]),
    ];
  }
  if (isRecord(value)) {
    return [
      finiteOr(value["x"], fallback[0]),
      finiteOr(value["y"], fallback[1]),
      finiteOr(value["z"], fallback[2]),
    ];
  }
  return [...fallback];
}

function toVec3Object(value: unknown): Vec3 {
  const [x, y, z] = toVec3Tuple(value, [0, 0, 0]);
  return { x, y, z };
}

function normalizeVec(v: Vec3Tuple, fallback: Vec3Tuple): Vec3Tuple {
  const len = Math.hypot(v[0], v[1], v[2]);
  if (!Number.isFinite(len) || len < 1e-12) return [...fallback];
  return [v[0] / len, v[1] / len, v[2] / len];
}

const crossTuple = (a: Vec3Tuple, b: Vec3Tuple): Vec3Tuple => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];

/* ------------------------------------------------------------------ */
/* per-section sanitizers                                              */
/* ------------------------------------------------------------------ */

const DEFAULT_LAYER: LayerState = { name: "Default", color: [150, 160, 175] };

function sanitizeLayers(value: unknown): LayerState[] {
  if (!Array.isArray(value)) return [{ ...DEFAULT_LAYER, color: [...DEFAULT_LAYER.color] as Vec3Tuple }];
  const seen = new Set<string>();
  const layers: LayerState[] = [];
  value.forEach((entry, i) => {
    if (!isRecord(entry)) return;
    const name = nonEmptyString(entry["name"]) ?? `Layer ${i + 1}`;
    if (seen.has(name)) return;
    seen.add(name);
    const layer: LayerState = { name, color: toVec3Tuple(entry["color"], DEFAULT_LAYER.color) };
    for (const key of ["layerHidden","layerLocked"] as const) {
      const raw = entry[key];
      if (isRecord(raw)) layer[key] = {
        meshIds: sanitizeStringArray(raw.meshIds), curveIds: sanitizeStringArray(raw.curveIds),
      };
    }
    layers.push(layer);
  });
  return layers.length > 0 ? layers : [{ ...DEFAULT_LAYER, color: [...DEFAULT_LAYER.color] as Vec3Tuple }];
}

function sanitizeMesh(value: unknown, index: number, fallbackLayer: string, strictColors: boolean): TriMeshData | null {
  if (!isRecord(value)) return null;
  const positions = Array.isArray(value["positions"])
    ? (value["positions"] as unknown[]).map((p) => toVec3Tuple(p, [0, 0, 0]))
    : [];
  const normals = Array.isArray(value["normals"])
    ? (value["normals"] as unknown[]).map((p) => toVec3Tuple(p, [0, 0, 0]))
    : [];
  const indices = Array.isArray(value["indices"])
    ? (value["indices"] as unknown[]).map((n) => Math.trunc(finiteOr(n, 0)))
    : [];
  const edges = Array.isArray(value["edges"])
    ? (value["edges"] as unknown[]).map((e) => toVec3Tuple(e, [0, 0, 0]))
    : [];
  const mesh: TriMeshData = {
    id: nonEmptyString(value["id"]) ?? `mesh_${index + 1}`,
    name: nonEmptyString(value["name"]) ?? `Mesh ${index + 1}`,
    layer: nonEmptyString(value["layer"]) ?? fallbackLayer,
    color: toVec3Tuple(value["color"], [180, 180, 180]),
    positions,
    normals,
    indices,
    edges,
  };
  for (const key of ["opacity", "roughness", "metalness"] as const) {
    const v = value[key];
    if (typeof v === "number" && Number.isFinite(v)) mesh[key] = v;
  }
  const source = readBakeSource(value["bakeSource"]);
  if (source) mesh.bakeSource = source;
  restoreProjectColors(mesh,value,strictColors);
  return mesh;
}

const CURVE_KINDS: readonly CurveKind[] = [
  "Polyline",
  "Line",
  "Circle",
  "Arc",
  "Rectangle",
  "Polygon",
  "Nurbs",
  "Helix",
];

function sanitizeCurve(value: unknown): CurveData | null {
  if (!isRecord(value)) return null;
  const points = Array.isArray(value["points"])
    ? (value["points"] as unknown[]).map(toVec3Object)
    : [];
  const kindRaw = value["kind"];
  const kind: CurveKind =
    typeof kindRaw === "string" && (CURVE_KINDS as readonly string[]).includes(kindRaw)
      ? (kindRaw as CurveKind)
      : "Polyline";
  const curve: CurveData = { points, closed: value["closed"] === true, kind };
  if (kind === "Arc" && !curve.closed && value["cadNonCircularArc"] === true) curve.cadNonCircularArc = true;
  const id = nonEmptyString(value["id"]);
  if (id) curve.id = id;
  const name = nonEmptyString(value["name"]);
  if (name) curve.name = name;
  const layer = nonEmptyString(value["layer"]);
  if (layer) curve.layer = layer;
  if (Array.isArray(value["color"])) curve.color = toVec3Tuple(value["color"], [61, 211, 245]);
  const source = readBakeSource(value["bakeSource"]);
  if (source) curve.bakeSource = source;
  return curve;
}

function defaultBlueprintGraph(name: string): BlueprintGraph {
  return {
    version: "1.0",
    name: name || "Untitled Blueprint",
    description: "",
    nodes: [
      {
        id: "event_begin_build",
        kind: "event.on_build",
        position: [120, 160],
        params: {},
        label: "Event BeginBuild",
      },
    ],
    wires: [],
  };
}

function sanitizeGraph(value: unknown, fallbackName: string): BlueprintGraph {
  if (!isRecord(value)) return defaultBlueprintGraph(fallbackName);
  const nodes: NodeInstance[] = Array.isArray(value["nodes"])
    ? (value["nodes"] as unknown[]).flatMap((entry, i) => {
        if (!isRecord(entry)) return [];
        const position = Array.isArray(entry["position"]) ? entry["position"] : [];
        const cleanParams = sanitizeGeneric(entry["params"], new WeakSet());
        const node: NodeInstance = {
          id: nonEmptyString(entry["id"]) ?? `node_${i + 1}`,
          kind: nonEmptyString(entry["kind"]) ?? "unknown",
          position: [finiteOr(position[0], 0), finiteOr(position[1], 0)],
          params: isRecord(cleanParams) ? (cleanParams as NodeInstance["params"]) : {},
        };
        if (typeof entry["preview"] === "boolean") node.preview = entry["preview"];
        if (typeof entry["label"] === "string") node.label = entry["label"];
        else if (entry["label"] === null) node.label = null;
        return [node];
      })
    : [];
  const wires: Wire[] = Array.isArray(value["wires"])
    ? (value["wires"] as unknown[]).flatMap((entry, i) => {
        if (!isRecord(entry)) return [];
        return [
          {
            id: nonEmptyString(entry["id"]) ?? `wire_${i + 1}`,
            from_node: sanitizeString(entry["from_node"]),
            from_pin: sanitizeString(entry["from_pin"]),
            to_node: sanitizeString(entry["to_node"]),
            to_pin: sanitizeString(entry["to_pin"]),
          },
        ];
      })
    : [];
  return {
    version: nonEmptyString(value["version"]) ?? "1.0",
    name: nonEmptyString(value["name"]) ?? fallbackName,
    description: sanitizeString(value["description"]),
    nodes,
    wires,
    ...(value["clusters"]===undefined?{}:{clusters:readBlueprintClusters(value["clusters"],nodes,wires)}),
    ...(Object.prototype.hasOwnProperty.call(value,"parameterSurface")?{parameterSurface:structuredClone(value["parameterSurface"])}:{}),
    ...(value["nativeWallControls"]===undefined?{}:{nativeWallControls:readNativeWallControlsV1(value["nativeWallControls"])}),
  };
}

function sanitizeCommentGroups(value: unknown): Tomo3DCommentGroup[] | undefined {
  if (!Array.isArray(value)) return undefined;
  return (value as unknown[]).flatMap((entry, i) => {
    if (!isRecord(entry)) return [];
    return [
      {
        id: nonEmptyString(entry["id"]) ?? `group_${i + 1}`,
        label: sanitizeString(entry["label"]),
        nodeIds: Array.isArray(entry["nodeIds"])
          ? (entry["nodeIds"] as unknown[]).filter((n): n is string => typeof n === "string")
          : [],
        x: finiteOr(entry["x"]),
        y: finiteOr(entry["y"]),
        width: finiteOr(entry["width"]),
        height: finiteOr(entry["height"]),
        color: nonEmptyString(entry["color"]) ?? "#888888",
      },
    ];
  });
}

const ANNOTATION_KINDS: ReadonlySet<string> = new Set([
  "dim_chain",
  "dim_linear",
  "dim_aligned",
  "dim_rotated",
  "dim_angle",
  "dim_radius",
  "dim_diameter",
  "dim_ordinate",
  "dim_area",
  "dim_volume",
  "dim_curve_length",
  "leader",
  "text",
  "dot",
  "hatch",
  "centermark",
  "revcloud",
]);

function sanitizeAnnotations(value: unknown): DraftingAnnotation[] | undefined {
  if (!Array.isArray(value)) return undefined;
  return (value as unknown[]).flatMap((entry) => {
    if (!isRecord(entry)) return [];
    const id = nonEmptyString(entry["id"]);
    const kind = entry["kind"];
    if (!id || typeof kind !== "string" || !ANNOTATION_KINDS.has(kind) || (kind==="dim_chain"&&!isDimensionChainGeometry(entry))) return [];
    const clean = sanitizeGeneric(entry, new WeakSet());
    return isRecord(clean) ? [clean as unknown as DraftingAnnotation] : [];
  });
}

const PAPER_SIZES: ReadonlySet<string> = new Set(["A4", "A3", "A1"]);
const DETAIL_VIEWS: ReadonlySet<string> = new Set(["top", "front", "right", "perspective"]);

function sanitizeLayoutSheet(value: unknown): LayoutSheet | undefined {
  if (!isRecord(value)) return undefined;
  const paperRaw = value["paperSize"];
  const details = Array.isArray(value["details"])
    ? (value["details"] as unknown[]).flatMap((entry, i) => {
        if (!isRecord(entry)) return [];
        const viewRaw = entry["view"];
        const scale = finiteOr(entry["scale"], 100);
        return [
          {
            id: nonEmptyString(entry["id"]) ?? `detail_${i + 1}`,
            name: nonEmptyString(entry["name"]) ?? `Detail ${i + 1}`,
            view:
              typeof viewRaw === "string" && DETAIL_VIEWS.has(viewRaw)
                ? (viewRaw as LayoutSheet["details"][number]["view"])
                : ("top" as const),
            scale: scale > 0 ? scale : 100,
          },
        ];
      })
    : [];
  return {
    paperSize:
      typeof paperRaw === "string" && PAPER_SIZES.has(paperRaw)
        ? (paperRaw as LayoutSheet["paperSize"])
        : "A4",
    ...(validBook(value.album) ? { album: value.album } : {}),
    ...(sanitizeDimensionStyle(value.dimensionStyle)?{dimensionStyle:sanitizeDimensionStyle(value.dimensionStyle)}:{}),
    project: sanitizeString(value["project"], "TOMO3D Project"),
    scale: sanitizeString(value["scale"], "1:100"),
    date: sanitizeString(value["date"], new Date().toISOString().slice(0, 10)),
    drawingNo: sanitizeString(value["drawingNo"], "A-101"),
    details:
      details.length > 0
        ? details
        : [{ id: "detail_1", name: "Detail 1", view: "top" as const, scale: 100 }],
  };
}

function sceneMetadata(raw:unknown){
  const scene=readScene(raw);
  if(!scene)return;
  if(scene.lights)scene.lights=sanitizeLights(scene.lights);
  if(scene.style)scene.style=sanitizeDisplayMode(scene.style);
  if(scene.axes)scene.axes=sanitizeCPlane(scene.axes);
  if(scene.sun&&(!isRecord(scene.sun.state)||!isRecord(scene.sun.lighting)))delete scene.sun;
  return scene;
}

function sanitizeNamedViews(value: unknown): Tomo3DNamedView[] | undefined {
  if (!Array.isArray(value)) return undefined;
  return (value as unknown[]).flatMap((entry, i) => {
    if (!isRecord(entry)) return [];
    return [
      {
        ...(entry.scene!==undefined?{scene:sceneMetadata(entry.scene)}:{}),
        ...(entry.render!==undefined?{render:readRenderView(entry.render)}:{}),
        id: nonEmptyString(entry["id"]) ?? `view_${i + 1}`,
        name: nonEmptyString(entry["name"]) ?? `View ${i + 1}`,
        position: toVec3Tuple(entry["position"], [0, 0, 0]),
        target: toVec3Tuple(entry["target"], [0, 0, 0]),
        createdAt: finiteOr(entry["createdAt"], 0),
      },
    ];
  });
}

function sanitizeCPlane(value: unknown): CPlaneState | undefined {
  if (!isRecord(value)) return undefined;
  // Match the live exact CPlane contract without normalizing an already valid
  // basis a second time; its stored coefficients are part of the project.
  if (isCPlaneState(value) && [...value.origin].every(Number.isFinite)) {
    const { name, origin, xAxis, yAxis } = value;
    const tolerance = 1e-8;
    if (Math.abs(Math.hypot(...xAxis) - 1) <= tolerance &&
        Math.abs(Math.hypot(...yAxis) - 1) <= tolerance &&
        Math.abs(dotPt(xAxis, yAxis)) <= tolerance)
      return { name: nonEmptyString(name) ?? "Custom", origin: [...origin], xAxis: [...xAxis], yAxis: [...yAxis] };
  }
  const origin = toVec3Tuple(value["origin"], [0, 0, 0]);
  const xAxisRaw = toVec3Tuple(value["xAxis"], [1, 0, 0]);
  const yAxisRaw = toVec3Tuple(value["yAxis"], [0, 1, 0]);
  const xAxis = normalizeVec(xAxisRaw, [1, 0, 0]);
  const zRaw = crossTuple(xAxis, yAxisRaw);
  const zLen = Math.hypot(zRaw[0], zRaw[1], zRaw[2]);
  const yAxis =
    Number.isFinite(zLen) && zLen > 1e-12
      ? normalizeVec(crossTuple(normalizeVec(zRaw, [0, 0, 1]), xAxis), [0, 1, 0])
      : normalizeVec(crossTuple([0, 0, 1], xAxis), [0, 1, 0]);
  return {
    name: nonEmptyString(value["name"]) ?? "Custom",
    origin,
    xAxis,
    yAxis,
  };
}

const LIGHT_DEFAULTS: Record<SceneLightKind, Omit<SceneLight, "id" | "name">> = {
  PointLight: {
    kind: "PointLight",
    position: [0, 0, 30],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 1.2,
    distance: 0,
    angleDeg: 45,
    enabled: true,
    castShadow: false,
  },
  Spotlight: {
    kind: "Spotlight",
    position: [0, -20, 40],
    target: [0, 0, 0],
    color: "#fff2df",
    intensity: 2,
    distance: 0,
    angleDeg: 35,
    enabled: true,
    castShadow: true,
  },
  DirectionalLight: {
    kind: "DirectionalLight",
    position: [40, -30, 60],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 2.2,
    distance: 0,
    angleDeg: 45,
    enabled: true,
    castShadow: true,
  },
  LinearLight: {
    kind: "LinearLight",
    position: [0, -15, 35],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 2,
    distance: 24,
    angleDeg: 45,
    enabled: true,
    castShadow: false,
  },
  RectangularLight: {
    kind: "RectangularLight",
    position: [0, -15, 35],
    target: [0, 0, 0],
    color: "#ffffff",
    intensity: 2,
    distance: 24,
    angleDeg: 45,
    enabled: true,
    castShadow: false,
  },
};

function sanitizeLights(value: unknown): SceneLight[] | undefined {
  if (!Array.isArray(value)) return undefined;
  return (value as unknown[]).flatMap((entry, i) => {
    if (!isRecord(entry)) return [];
    const kindRaw = entry["kind"];
    const kind: SceneLightKind =
      typeof kindRaw === "string" && kindRaw in LIGHT_DEFAULTS
        ? (kindRaw as SceneLightKind)
        : "PointLight";
    const defaults = LIGHT_DEFAULTS[kind];
    const photometry = readPhotometry(entry["photometry"]);
    const intensity = finiteOr(entry["intensity"], defaults.intensity);
    const distance = finiteOr(entry["distance"], defaults.distance);
    const angleDeg = Math.min(
      179,
      Math.max(1, finiteOr(entry["angleDeg"], defaults.angleDeg)),
    );
    return [
      {
        id: nonEmptyString(entry["id"]) ?? `light_${i + 1}`,
        name: nonEmptyString(entry["name"]) ?? `${kind} ${i + 1}`,
        kind,
        ...(photometry ? { photometry } : {}),
        position: toVec3Tuple(entry["position"], defaults.position),
        target: toVec3Tuple(entry["target"], defaults.target),
        color: nonEmptyString(entry["color"]) ?? defaults.color,
        intensity: intensity >= 0 ? intensity : defaults.intensity,
        distance: distance >= 0 ? distance : defaults.distance,
        angleDeg,
        enabled: typeof entry["enabled"] === "boolean" ? entry["enabled"] : defaults.enabled,
        castShadow:
          typeof entry["castShadow"] === "boolean" ? entry["castShadow"] : defaults.castShadow,
        ...(typeof entry["width"]==="number"&&Number.isFinite(entry["width"])&&entry["width"]>0?{width:entry["width"]}:{}),
        ...(typeof entry["height"]==="number"&&Number.isFinite(entry["height"])&&entry["height"]>0?{height:entry["height"]}:{}),
        ...(Array.isArray(entry["up"])&&entry["up"].length===3&&entry["up"].every(v=>typeof v==="number"&&Number.isFinite(v))&&Math.hypot(...entry["up"])>0?{up:toVec3Tuple(entry["up"],[0,1,0])}:{}),
        ...(nonEmptyString(entry["layer"])?{layer:nonEmptyString(entry["layer"])??undefined}:{}),
        ...(nonEmptyString(entry["layerId"])?{layerId:nonEmptyString(entry["layerId"])??undefined}:{}),
        ...(typeof entry["hidden"]==="boolean"?{hidden:entry["hidden"]}:{}),
        ...(typeof entry["locked"]==="boolean"?{locked:entry["locked"]}:{}),
      },
    ];
  });
}

const DISPLAY_MODES: ReadonlySet<string> = new Set([
  "shaded",
  "wireframe",
  "ghosted",
  "xray",
  "rendered",
  "arctic",
  "technical",
  "pen",
  "zebra",
  "emap",
  "draftangle",
  "artistic",
  "monochrome",
  "concept",
]);

function sanitizeDisplayMode(value: unknown): DisplayMode | undefined {
  return typeof value === "string" && DISPLAY_MODES.has(value)
    ? (value as DisplayMode)
    : undefined;
}

function sanitizeOptions(value: unknown): RhinoOptionsState | undefined {
  if (!isRecord(value)) return undefined;
  const clean = sanitizeGeneric(value, new WeakSet());
  return isRecord(clean) ? (clean as unknown as RhinoOptionsState) : undefined;
}

function sanitizeVec3Tuple(value: unknown): [number, number, number] {
  if (Array.isArray(value)) {
    return [finiteOr(value[0]), finiteOr(value[1]), finiteOr(value[2])];
  }
  if (isRecord(value)) {
    return [finiteOr(value["x"]), finiteOr(value["y"]), finiteOr(value["z"])];
  }
  return [0, 0, 0];
}

function sanitizeStringArray(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return [...new Set(value.filter((v): v is string => typeof v === "string" && v.length > 0))];
}

function sanitizeGroups(value: unknown): Tomo3DObjectGroup[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const out: Tomo3DObjectGroup[] = [];
  value.forEach((entry, i) => {
    if (!isRecord(entry)) return;
    const ids = sanitizeStringArray(entry["memberIds"] ?? entry["ids"]);
    const name = nonEmptyString(entry["name"]) ?? `Group ${i + 1}`;
    out.push({ name, ids, memberIds: ids });
  });
  return out;
}

function sanitizeBlocks(value: unknown, fallbackLayer: string, strictColors: boolean): Tomo3DBlockDef[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const out: Tomo3DBlockDef[] = [];
  value.forEach((entry, i) => {
    if (!isRecord(entry)) return;
    const name = nonEmptyString(entry["name"]) ?? `Block ${i + 1}`;
    const rawMeshes = Array.isArray(entry["meshes"]) ? (entry["meshes"] as unknown[]) : [];
    const meshes = rawMeshes.flatMap((m, mi) => {
      const mesh = sanitizeMesh(m, mi, fallbackLayer, strictColors);
      return mesh ? [mesh] : [];
    });
    const rawCurves = Array.isArray(entry["curves"]) ? (entry["curves"] as unknown[]) : [];
    const curves = rawCurves.flatMap((c) => {
      const curve = sanitizeCurve(c);
      return curve ? [curve] : [];
    });
    out.push({ name, basePoint: sanitizeVec3Tuple(entry["basePoint"]), meshes, curves });
  });
  return out;
}

function sanitizeBlockInstances(value: unknown): Tomo3DBlockInstance[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const out: Tomo3DBlockInstance[] = [];
  value.forEach((entry, i) => {
    if (!isRecord(entry)) return;
    const id = nonEmptyString(entry["id"]) ?? nonEmptyString(entry["instanceId"]) ?? `block-${i + 1}`;
    const members = sanitizeStringArray(entry["memberIds"] ?? entry["objectIds"]);
    out.push({
      id,
      instanceId: id,
      blockName: nonEmptyString(entry["blockName"]) ?? "Block",
      insertion: sanitizeVec3Tuple(entry["insertion"]),
      scale: finiteOr(entry["scale"], 1),
      angleDeg: finiteOr(entry["angleDeg"]),
      objectIds: members,
      memberIds: members,
    });
  });
  return out;
}

function sanitizeSunStudy(value: unknown): SunStudyState | undefined {
  if (!isRecord(value)) return undefined;
  return sanitizeGeneric(value, new WeakSet()) as SunStudyState;
}

function sanitizeLayerStates(value: unknown): SavedLayerState[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const out: SavedLayerState[] = [];
  for (const entry of value) {
    if (!isRecord(entry)) continue;
    out.push(sanitizeGeneric(entry, new WeakSet()) as SavedLayerState);
  }
  return out;
}

function sanitizeSubDCages(
  value: unknown,
  meshes: TriMeshData[],
): Tomo3DSubDCage[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const sceneById = new Map(meshes.map((mesh) => [mesh.id, mesh] as const));
  const seen = new Set<string>();
  const cages: Tomo3DSubDCage[] = [];
  const asIndex = (index: unknown, vertexCount: number): index is number =>
    typeof index === "number" && Number.isInteger(index) && index >= 0 && index < vertexCount;

  for (const entry of value) {
    if (!isRecord(entry) || typeof entry["meshId"] !== "string") continue;
    const meshId = entry["meshId"], mesh = sceneById.get(meshId), raw = entry["cage"];
    if (!mesh || seen.has(meshId) || !isRecord(raw)) continue;
    const { vertices, faces, creases, smooth, level } = raw;
    if (!Array.isArray(vertices) || vertices.length < 3 || vertices.length > 100_000
      || !Array.isArray(faces) || faces.length === 0 || faces.length > 100_000
      || typeof smooth !== "boolean" || typeof level !== "number"
      || !Number.isInteger(level) || level < 0 || level > 4) continue;
    const vertexCount = vertices.length;
    const cleanVertices: SubDCage["vertices"] = [];
    let valid = true;
    for (const point of vertices) {
      if (!Array.isArray(point) || point.length !== 3
        || ![...point].every((coord) => typeof coord === "number" && Number.isFinite(coord))) {
        valid = false; break;
      }
      cleanVertices.push([point[0], point[1], point[2]]);
    }
    if (!valid) continue;
    const cleanFaces: SubDCage["faces"] = [];
    let corners = 0;
    for (const face of faces) {
      if (!Array.isArray(face) || face.length < 3
        || ![...face].every((i) => asIndex(i, vertexCount))
        || new Set(face).size !== face.length) {
        valid = false; break;
      }
      corners += face.length;
      if (corners > 400_000) { valid = false; break; }
      cleanFaces.push([...face]);
    }
    if (!valid) continue;
    // Retain the baked mesh if a malformed or excessive cage cannot be safely edited.
    // After the first quad subdivision, each additional level quadruples face count.
    if (level > 0 && corners * 4 ** (level - 1) > 1_000_000) continue;
    const cleanCreases: NonNullable<SubDCage["creases"]> = [];
    if (creases !== undefined) {
      if (!Array.isArray(creases) || creases.length > corners) continue;
      for (const edge of creases) {
        if (!Array.isArray(edge) || edge.length !== 2 || edge[0] === edge[1]
          || ![...edge].every((i) => asIndex(i, vertexCount))) {
          valid = false; break;
        }
        cleanCreases.push([edge[0], edge[1]]);
      }
    }
    if (!valid) continue;
    const weights = raw["softCreases"];
    if (weights !== undefined && (!Array.isArray(weights) || weights.length > corners)) continue;
    const soft = weights === undefined ? [] : readSoftCreases(weights,cleanFaces,cleanCreases);
    if (!soft) continue;
    seen.add(meshId);
    cages.push({
      meshId,
      cage: {
        vertices: cleanVertices, faces: cleanFaces, smooth, level,
        name: mesh.name, color: [...mesh.color], layer: mesh.layer,
        ...(soft.length ? { softCreases: soft } : {}),
        ...(creases === undefined ? {} : { creases: cleanCreases }),
      },
    });
  }
  return cages;
}

function sanitizeSavedAt(value: unknown): string {
  if (typeof value === "string" && value.trim().length > 0) {
    const t = Date.parse(value);
    if (Number.isFinite(t)) return new Date(t).toISOString();
  }
  if (typeof value === "number" && Number.isFinite(value)) {
    try {
      return new Date(value).toISOString();
    } catch {
      /* fall through to now */
    }
  }
  return new Date().toISOString();
}

/* ------------------------------------------------------------------ */
/* build / serialize                                                   */
/* ------------------------------------------------------------------ */

function hasCanonicalCacheMarker(value:unknown) {
  return Array.isArray(value) && value.some(mesh=>isRecord(mesh) && mesh[CANONICAL_CACHE_OWNER]!==undefined);
}

function buildProjectFrom(
  source: Record<string, unknown>,
  graphOverride?: unknown,
  historyMode: "save" | "open" = "open",
  strictColors = false,
): Tomo3DProjectFile {
  const layers = sanitizeLayers(source["layers"]);
  const firstLayer = layers[0]?.name ?? "Default";
  const blueprint = sanitizeGraph(
    graphOverride ?? source["blueprint"] ?? source["graph"],
    nonEmptyString(source["name"]) ?? "Untitled",
  );
  const name =
    nonEmptyString(source["name"]) ??
    nonEmptyString(blueprint.name) ??
    "Untitled";
  const activeRaw = nonEmptyString(source["activeLayer"]);
  const activeLayer =
    activeRaw && layers.some((l) => l.name === activeRaw) ? activeRaw : firstLayer;
  const meshes = Array.isArray(source["meshes"])
    ? (source["meshes"] as unknown[]).flatMap((entry, i) => {
        const mesh = sanitizeMesh(entry, i, firstLayer, strictColors);
        return mesh ? [mesh] : [];
      })
    : [];
  const curves = Array.isArray(source["curves"])
    ? (source["curves"] as unknown[]).flatMap((entry) => {
        const curve = sanitizeCurve(entry);
        return curve ? [curve] : [];
      })
    : [];

  const project: Tomo3DProjectFile = {
    schemaVersion: TOMO3D_PROJECT_SCHEMA_VERSION,
    app: TOMO3D_PROJECT_APP,
    savedAt: sanitizeSavedAt(source["savedAt"]),
    name,
    meshes,
    curves,
    layers,
    activeLayer,
    blueprint,
  };

  const commentGroups = sanitizeCommentGroups(source["commentGroups"]);
  if (commentGroups !== undefined) project.commentGroups = commentGroups;
  const annotations = sanitizeAnnotations(source["annotations"]);
  if (annotations !== undefined) project.annotations = annotations;
  const layoutSheet = sanitizeLayoutSheet(source["layoutSheet"]);
  if (layoutSheet !== undefined) project.layoutSheet = layoutSheet;
  const namedViews = sanitizeNamedViews(source["namedViews"]);
  if (namedViews !== undefined) project.namedViews = namedViews;
  const cplane = sanitizeCPlane(source["cplane"]);
  if (cplane !== undefined) project.cplane = cplane;
  const lights = sanitizeLights(source["lights"]);
  if (lights !== undefined) project.lights = lights;
  const displayMode = sanitizeDisplayMode(source["displayMode"]);
  if (displayMode !== undefined) project.displayMode = displayMode;
  const options = sanitizeOptions(source["options"]);
  if (options !== undefined) project.options = options;
  const links = projectHistoryLinks(source["historyLinks"],meshes,curves,historyMode);
  if (links.length) project.historyLinks = links;
  const props = projectArchProps(source["archPropsMap"],meshes);
  if (Object.keys(props).length) project.archPropsMap = props;
  const groups = sanitizeGroups(source["groups"]);
  if (groups !== undefined) project.groups = groups;
  const blocks = sanitizeBlocks(source["blocks"], firstLayer, strictColors);
  if (blocks !== undefined) project.blocks = blocks;
  const blockInstances = sanitizeBlockInstances(source["blockInstances"]);
  if (blockInstances !== undefined) project.blockInstances = blockInstances;
  const sunStudy = sanitizeSunStudy(source["sunStudy"]);
  if (sunStudy !== undefined) project.sunStudy = sunStudy;
  const environment=readSkyEnvironment(source["environment"]);if(environment)project.environment=environment;
  const layerStates = sanitizeLayerStates(source["layerStates"]);
  if (layerStates !== undefined) project.layerStates = layerStates;
  const referenceImages = sanitizeReferenceImages(source["referenceImages"]);
  if (referenceImages !== undefined) project.referenceImages = referenceImages;
  const subdCages = sanitizeSubDCages(source["subdCages"], meshes);
  if (subdCages !== undefined) project.subdCages = subdCages;
  if (Array.isArray(source["hiddenMeshIds"])) {
    const meshIds = new Set(meshes.map((m) => m.id));
    project.hiddenMeshIds = sanitizeStringArray(source["hiddenMeshIds"]).filter((id) => meshIds.has(id));
  }
  if (Array.isArray(source["hiddenCurveIds"])) {
    const curveIds = new Set(curves.map((c) => c.id));
    project.hiddenCurveIds = sanitizeStringArray(source["hiddenCurveIds"]).filter((id) => curveIds.has(id));
  }

  if (Array.isArray(source["lockedMeshIds"])) {
    const ids = new Set(meshes.map(m=>m.id));
    project.lockedMeshIds = sanitizeStringArray(source["lockedMeshIds"]).filter(id=>ids.has(id));
  }
  if (Array.isArray(source["lockedCurveIds"])) {
    const ids = new Set(curves.map(c=>c.id));
    project.lockedCurveIds = sanitizeStringArray(source["lockedCurveIds"]).filter(id=>ids.has(id));
  }
  project.layers = trimLayerOwners(layers, meshes, curves, project.hiddenMeshIds ?? [], project.hiddenCurveIds ?? [],
    project.lockedMeshIds ?? [], project.lockedCurveIds ?? []);
  const version = source["schemaVersion"];
  if (version===MIXED_CANONICAL_PROJECT_SCHEMA_VERSION || source["canonicalDisplayIds"]!==undefined) {
    if (version!==undefined && version!==MIXED_CANONICAL_PROJECT_SCHEMA_VERSION)
      throw Error("Canonical display bindings require numeric schemaVersion 9.");
    const assets=source["cadLineReferences"];
    if (assets!==undefined) {
      // Open verifies the wire envelope. A live Save may only carry the
      // already-certified, immutable references from the document.
      if (historyMode==="save" && (!Array.isArray(assets) || !isCertifiedRetainedDxf(assets)))
        throw Error("Mixed canonical projects require certified retained CAD references.");
      project.cadLineReferences=readRetainedDxfAssets(assets);
    }
    const {canonicalBodies,canonicalDisplayIds}=mixedCanonicalEnvelope(
      source["canonicalBodies"],source["canonicalDisplayIds"],project,{source,open:historyMode==="open"});
    project.schemaVersion=MIXED_CANONICAL_PROJECT_SCHEMA_VERSION;
    project.canonicalBodies=canonicalBodies;
    project.canonicalDisplayIds=canonicalDisplayIds;
    if (historyMode==="save") {
      const owned=new Set(canonicalDisplayIds);
      project.meshes=project.meshes.map(mesh=>owned.has(mesh.id)?{...mesh,[CANONICAL_CACHE_OWNER]:mesh.id}:mesh);
    }
    return project;
  }
  if (hasCanonicalCacheMarker(source["meshes"]))
    throw Error("Canonical display ownership markers require schema 9.");
  const combined = version===REFERENCED_CANONICAL_PROJECT_SCHEMA_VERSION ||
    (version===undefined && source["canonicalBodies"]!==undefined && source["cadLineReferences"]!==undefined);
  if (combined) {
    if (source["exactBodies"]!==undefined) throw Error("Referenced canonical projects cannot include legacy exact bodies.");
    const cadLineReferences = readRetainedDxfAssets(source["cadLineReferences"]);
    if (!cadLineReferences.length) throw Error("Referenced canonical projects require retained CAD references.");
    // Validate the canonical portion with the unchanged v5 bindings. In
    // particular, no ordinary meshes, curves or editable CAD records join it.
    project.canonicalBodies=canonicalEnvelope(source["canonicalBodies"],project,
      {...source,schemaVersion:CANONICAL_PROJECT_SCHEMA_VERSION});
    project.cadLineReferences=cadLineReferences;
    project.schemaVersion=REFERENCED_CANONICAL_PROJECT_SCHEMA_VERSION;
    return project;
  }
  if (source["cadLineReferences"]!==undefined || version===RETAINED_DXF_PROJECT_SCHEMA_VERSION) {
    const cadLineReferences=readRetainedDxfAssets(source["cadLineReferences"]);
    if (cadLineReferences.length) {
      if (source["canonicalBodies"]!==undefined || source["exactBodies"]!==undefined ||
          source["schemaVersion"]===CANONICAL_PROJECT_SCHEMA_VERSION || exactSchema(source["schemaVersion"]))
        throw Error("Retained CAD references cannot share an exact project.");
      project.cadLineReferences=cadLineReferences;
      project.schemaVersion=RETAINED_DXF_PROJECT_SCHEMA_VERSION;
      return project;
    }
    if (source["schemaVersion"]===RETAINED_DXF_PROJECT_SCHEMA_VERSION) throw Error("Empty retained CAD project.");
  }
  if (source["canonicalBodies"]!==undefined || source["schemaVersion"]===CANONICAL_PROJECT_SCHEMA_VERSION) {
    project.canonicalBodies=canonicalEnvelope(source["canonicalBodies"],project,source);
    project.schemaVersion=CANONICAL_PROJECT_SCHEMA_VERSION;
  } else if (source["exactBodies"]!==undefined || exactSchema(source["schemaVersion"])) {
    project.exactBodies=exactEnvelope(source["exactBodies"],project,source);
    project.schemaVersion=project.exactBodies.length===1 ? EXACT_PROJECT_SCHEMA_VERSION : MULTI_EXACT_PROJECT_SCHEMA_VERSION;
  }
  return project;
}

/** Build a sanitized v2 project object from loose document state. */
export function buildTomo3DProject(
  state?: Tomo3DProjectState | Partial<Tomo3DProjectFile> | null,
): Tomo3DProjectFile {
  const source: Record<string, unknown> = isRecord(state)
    ? (state as unknown as Record<string, unknown>)
    : {};
  return buildProjectFrom(source, undefined, "save");
}

/** Formal save only. Validate before legacy normalization can replace invalid
 * coordinates, truncate indices or silently discard an authored cage. */
export function serializeTomo3DProjectStrict(state: Tomo3DProjectState): string {
  if (!state || typeof state !== "object" || Array.isArray(state)) throw Error("project: missing document snapshot");
  function list<T>(items: T[], path: string): T[] {
    if (!Array.isArray(items)) throw Error(path + ": expected array");
    return items;
  }
  function point(p: Vec3Tuple, path: string) {
    if (!Array.isArray(p) || p.length !== 3) throw Error(path + ": expected XYZ");
    for (let i = 0; i < 3; i++) {
      if (!Number.isFinite(p[i])) throw Error(path + "[" + i + "]: non-finite coordinate");
    }
  }
  function index(n: number, count: number, path: string) {
    if (!Number.isInteger(n) || n < 0 || n >= count) throw Error(path + ": invalid vertex index " + n);
  }
  function add(ids: Set<string>, id: string, path: string) {
    if (!nonEmptyString(id)) throw Error(path + ": missing ID");
    if (ids.has(id)) throw Error(path + ": duplicate ID " + id);
    ids.add(id);
  }
  function objects(meshes: TriMeshData[], curves: CurveData[], prefix: string) {
    const meshIds = new Set<string>(), curveIds = new Set<string>();
    for (const [i,m] of list(meshes,prefix+"meshes").entries()) {
      const path = prefix + "meshes[" + i + "]";
      add(meshIds,m?.id,path+".id");
      const label = path+" ("+m.id+").";
      for (const key of ["positions","normals","edges"] as const) {
        for (const [j,p] of list(m[key],label+key).entries()) point(p,label+key+"["+j+"]");
      }
      for (const [j,n] of list(m.indices,label+"indices").entries()) index(n,m.positions.length,label+"indices["+j+"]");
      if (m.indices.length % 3) throw Error(label+"indices: incomplete triangle");
    }
    for (const [i,c] of list(curves,prefix+"curves").entries()) {
      const path = prefix + "curves[" + i + "]";
      if (c?.id !== undefined) add(curveIds,c.id,path+".id");
      for (const [j,p] of list(c?.points,path+".points").entries()) {
        for (const axis of ["x","y","z"] as const) {
          if (!Number.isFinite(p?.[axis])) throw Error(path+" ("+(c.id ?? c.name ?? "curve")+").points["+j+"]."+axis+": non-finite coordinate");
        }
      }
    }
    return {meshIds,curveIds};
  }

  const {meshes = [], curves = [], blocks = [], blockInstances = [], subdCages = []} = state;
  const {meshIds,curveIds} = objects(meshes,curves,"");
  validateBlockMembers(blockInstances);
  const names = new Set<string>(), instances = new Set<string>(), bound = new Set<string>();
  for (const [i,b] of list(blocks,"blocks").entries()) {
    const path = "blocks["+i+"].";
    add(names,b?.name,path+"name");
    point(b.basePoint,path+"basePoint");
    objects(b.meshes,b.curves,path);
  }
  for (const [i,b] of list(blockInstances,"blockInstances").entries()) {
    const path = "blockInstances["+i+"].";
    add(instances,b?.id,path+"id");
    if (!names.has(b.blockName)) throw Error(path+"blockName: unknown definition "+b.blockName);
    point(b.insertion,path+"insertion");
    for (const [j,id] of list(b.memberIds ?? b.objectIds,path+"objectIds").entries()) {
      if (!meshIds.has(id) && !curveIds.has(id)) throw Error(path+"objectIds["+j+"]: unknown object "+id);
    }
  }
  for (const [i,entry] of list(subdCages,"subdCages").entries()) {
    const path = "subdCages["+i+"].";
    add(bound,entry?.meshId,path+"meshId");
    if (!meshIds.has(entry.meshId)) throw Error(path+"meshId: unknown mesh "+entry.meshId);
    const cage = entry.cage;
    for (const [j,v] of list(cage?.vertices,path+"cage.vertices").entries()) point(v,path+"cage.vertices["+j+"]");
    for (const [j,f] of list(cage.faces,path+"cage.faces").entries()) {
      const field = path+"cage.faces["+j+"]";
      for (const [k,n] of list(f,field).entries()) index(n,cage.vertices.length,field+"["+k+"]");
    }
  }
  // Do not use serializeTomo3DProject: its compatibility fallback is a blank project.
  try {
    const file = buildProjectFrom(state as unknown as Record<string, unknown>, undefined, "save", true);
    if ((file.subdCages?.length ?? 0) !== subdCages.length) {
      const kept = new Set(file.subdCages?.map(c => c.meshId));
      throw Error("subdCages["+subdCages.findIndex(c => !kept.has(c.meshId))+"].cage: invalid or exceeds editing limits");
    }
    const json = JSON.stringify(file,null,2);
    if (!json) throw Error("empty JSON");
    return json+"\n";
  } catch (error) {
    throw Error("project serialization: "+(error instanceof Error ? error.message : String(error)));
  }
}

/**
 * Serialize document state to a `.tomo3d.json` v2 string.
 * Legacy v2 sanitizes non-finite numbers. Exact projects must fail closed.
 */
export function serializeTomo3DProject(
  state?: Tomo3DProjectState | Partial<Tomo3DProjectFile> | null,
): string {
  if (state && (state.cadLineReferences!==undefined || state.canonicalBodies!==undefined || state.exactBodies!==undefined ||
      state.canonicalDisplayIds!==undefined || hasCanonicalCacheMarker(state.meshes) ||
      ("schemaVersion" in state && (state.schemaVersion===CANONICAL_PROJECT_SCHEMA_VERSION ||
        state.schemaVersion===MIXED_CANONICAL_PROJECT_SCHEMA_VERSION || state.schemaVersion===RETAINED_DXF_PROJECT_SCHEMA_VERSION ||
        state.schemaVersion===REFERENCED_CANONICAL_PROJECT_SCHEMA_VERSION || exactSchema(state.schemaVersion)))))
    return serializeTomo3DProjectStrict(state);
  try {
    return `${JSON.stringify(buildTomo3DProject(state), null, 2)}\n`;
  } catch {
    try {
      return `${JSON.stringify(buildProjectFrom({}), null, 2)}\n`;
    } catch {
      return "{\"schemaVersion\":2,\"app\":\"TOMO3D\"}\n";
    }
  }
}

/* ------------------------------------------------------------------ */
/* deserialize / migrate                                               */
/* ------------------------------------------------------------------ */

function schemaVersionNumber(value: unknown): number | null {
  if (typeof value === "number" && Number.isFinite(value)) return value;
  if (typeof value === "string" && value.trim().length > 0) {
    const n = Number(value);
    return Number.isFinite(n) ? n : null;
  }
  return null;
}

function looksLikeBlueprintGraph(value: Record<string, unknown>): boolean {
  return Array.isArray(value["nodes"]) && Array.isArray(value["wires"]);
}

/**
 * Parse a `.tomo3d.json` v2 or exact v3 file — or migrate a legacy v1
 * `.blueprint.json` file (bare BlueprintGraph, or a
 * `{ schemaVersion: 1, blueprint, ... }` wrapper) — into a v2
 * project. Never throws.
 */
export function deserializeTomo3DProject(raw: string): Tomo3DDeserializeResult {
  try {
    if (typeof raw !== "string") {
      return { ok: false, error: "Project data must be a string." };
    }
    if (raw.trim().length === 0) {
      return { ok: false, error: "Project data is empty." };
    }
    let parsed: unknown;
    try {
      parsed = JSON.parse(raw);
    } catch (e) {
      return {
        ok: false,
        error: `Invalid JSON: ${e instanceof Error ? e.message : String(e)}`,
      };
    }
    if (!isRecord(parsed)) {
      return { ok: false, error: "Project file must contain a JSON object." };
    }

    // Missing units are legacy-compatible. An explicit unknown unit must not
    // display as metres and then be saved again as the unsupported value.
    const options = parsed["options"];
    if (isRecord(options) && "units" in options) {
      const units: Record<RhinoOptionsState["units"], true> = { mm: true, cm: true, m: true, ft: true, in: true };
      if (typeof options.units !== "string" || !Object.prototype.hasOwnProperty.call(units, options.units)) {
        return { ok: false, error: "Invalid options.units: expected mm, cm, m, ft or in." };
      }
    }
    const app = parsed["app"];
    const schemaVersion = schemaVersionNumber(parsed["schemaVersion"]);
    // Only a missing version may use legacy graph detection. An explicit
    // malformed tag could otherwise lose unsupported data on the next Save.
    if (schemaVersion === null && Object.prototype.hasOwnProperty.call(parsed, "schemaVersion")) {
      return { ok: false, error: "Invalid project schemaVersion (supported: 1, 2, exact 3/4/5, CAD references 6, referenced canonical 8, mixed canonical 9)." };
    }

    const mixed=parsed["schemaVersion"]===MIXED_CANONICAL_PROJECT_SCHEMA_VERSION;
    if (schemaVersion===MIXED_CANONICAL_PROJECT_SCHEMA_VERSION && (!mixed || app!==TOMO3D_PROJECT_APP))
      return {ok:false,error:"Mixed canonical projects require numeric schemaVersion 9 and the TOMO3D app tag."};
    if (Object.prototype.hasOwnProperty.call(parsed,"canonicalDisplayIds")!==mixed)
      return {ok:false,error:"Numeric schemaVersion 9 requires canonicalDisplayIds and vice versa."};
    const combined=parsed["schemaVersion"]===REFERENCED_CANONICAL_PROJECT_SCHEMA_VERSION;
    if (schemaVersion===REFERENCED_CANONICAL_PROJECT_SCHEMA_VERSION && !combined)
      return {ok:false,error:"Referenced canonical projects require numeric schemaVersion 8."};
    if (combined && app!==TOMO3D_PROJECT_APP)
      return {ok:false,error:"Referenced canonical projects require the TOMO3D app tag."};
    const canonical=mixed || combined || parsed["schemaVersion"]===CANONICAL_PROJECT_SCHEMA_VERSION;
    if (Object.prototype.hasOwnProperty.call(parsed,"canonicalBodies")!==canonical)
      return {ok:false,error:"Numeric schemaVersion 5, 8 or 9 requires canonicalBodies and vice versa."};
    const exact = exactSchema(parsed["schemaVersion"]);
    if (Object.prototype.hasOwnProperty.call(parsed,"exactBodies") !== exact) {
      return {ok:false,error:"Unsupported project: numeric schemaVersion 3/4 requires exactBodies and vice versa."};
    }
    const hasRetained=Object.prototype.hasOwnProperty.call(parsed,"cadLineReferences");
    const retained=combined || parsed["schemaVersion"]===RETAINED_DXF_PROJECT_SCHEMA_VERSION || (mixed && hasRetained);
    if (hasRetained!==retained || (schemaVersion===RETAINED_DXF_PROJECT_SCHEMA_VERSION && !retained))
      return {ok:false,error:"Numeric schemaVersion 6 or 8 requires cadLineReferences; only schema 9 may carry them optionally."};
    if (canonical || exact) checkExactProjectKeys(raw,mixed);
    if (retained) checkRetainedDxfProjectKeys(raw);
    if (schemaVersion === TOMO3D_PROJECT_SCHEMA_VERSION || exact || canonical || retained) {
      if (typeof app === "string" && app.length > 0 && !isTomo3DProjectApp(app)) {
        return {
          ok: false,
          error: `Unrecognized project app "${app}" (expected "${TOMO3D_PROJECT_APP}").`,
        };
      }
      validateBlockMembers(parsed["blockInstances"]);
      const project = buildProjectFrom(parsed, undefined, "open", true);
      // Instances resolve definitions by name. Match strict Save even for unused definitions.
      const names = new Set<string>();
      for (const [i, block] of (project.blocks ?? []).entries()) {
        if (names.has(block.name)) throw Error("blocks[" + i + "].name: duplicate definition " + block.name);
        names.add(block.name);
      }
      if (project.blockInstances?.length) {
        const ids = new Set([...project.meshes,...project.curves].map(item=>item.id));
        for (const instance of project.blockInstances) {
          if (!names.has(instance.blockName)) throw Error("blockInstances: missing definition " + instance.blockName);
          for (const id of instance.objectIds) if (!ids.has(id)) throw Error("blockInstances: missing member " + id);
        }
      }
      return { ok: true, migratedFromV1: false, project };
    }

    if (schemaVersion === null || schemaVersion === 1) {
      const graphOverride = isRecord(parsed["blueprint"])
        ? parsed["blueprint"]
        : isRecord(parsed["graph"])
          ? parsed["graph"]
          : looksLikeBlueprintGraph(parsed)
            ? parsed
            : undefined;
      const hasProjectFields =
        graphOverride !== undefined ||
        "meshes" in parsed ||
        "curves" in parsed ||
        "layers" in parsed ||
        "blueprint" in parsed;
      if (!hasProjectFields) {
        return {
          ok: false,
          error:
            "Unrecognized project format: expected a v2 .tomo3d.json project or a v1 .blueprint.json graph.",
        };
      }
      return {
        ok: true,
        migratedFromV1: true,
        project: buildProjectFrom(parsed, graphOverride),
        ...(graphOverride === parsed && Object.keys(parsed).every(key =>
          ["schemaVersion", "version", "name", "description", "nodes", "wires", "clusters", "commentGroups", "nativeWallControls"].includes(key))
          ? { standaloneBlueprint: true as const } : {}),
      };
    }

    return {
      ok: false,
      error: `Unsupported TOMO3D project schemaVersion ${String(
        parsed["schemaVersion"],
      )} (supported: 1, 2, exact 3/4/5, CAD references 6, referenced canonical 8, mixed canonical 9).`,
    };
  } catch (e) {
    return {
      ok: false,
      error: `Failed to read project: ${e instanceof Error ? e.message : String(e)}`,
    };
  }
}

/* ------------------------------------------------------------------ */
/* filenames                                                           */
/* ------------------------------------------------------------------ */

export { isTomo3DProjectFileName } from "./projectFileNames";

/** Safe download filename for a project, e.g. `Tower.tomo3d.json`. */
export function tomo3DProjectFileName(name?: string | null): string {
  const requested = typeof name === "string" ? name.trim() : "";
  const shortExtension = /\.tomo$/i.exec(requested)?.[0];
  const stem = shortExtension ? requested.slice(0, -shortExtension.length) : requested
    .replace(/\.(tomo3d|openrhino|blueprint)\.json$/i, "")
    .replace(/\.json$/i, "");
  const cleaned = stem
    .replace(/[\\/:*?"<>|]+/g, "-")
    .replace(/\s+/g, " ")
    .replace(/^[.\s]+|[.\s]+$/g, "")
    .trim();
  return `${cleaned.length > 0 ? cleaned : "Untitled"}${shortExtension ?? TOMO3D_PROJECT_EXTENSION}`;
}
