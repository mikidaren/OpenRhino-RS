import type { PluginCommandContext } from "../app/commands/pluginCommands";
import { exactLayoutGeometryV2 } from "../app/exactLayoutGeometryV2";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { LayerState, Pt } from "../app/types";
import type { ArchObjectProps, RhinoOptionsState, RhinoUnitSystem, TriMeshData } from "../types/blueprint";
import { position, type Solar } from "../render/solar";

export interface SceneSource {
  assets?: import("../tomoAsset/workspace").Workspace;
  layers: readonly LayerState[];
  hidden: readonly string[];
  displayUnits: RhinoUnitSystem;
  lighting: Partial<RhinoOptionsState["render"]> & { physicalSun?: Solar };
  projection?: KernelReadProjectionV2;
}

type Graph = Extract<KernelReadProjectionV2["documentGraph"], { status: "ready" }>;
type NativeMetadata = Pick<Graph, "layers" | "objects" | "instances" | "materials" | "ifc">;

function metadata(view: KernelReadProjectionV2 | undefined) {
  if (!view || typeof view !== "object") return undefined;
  const graph = view.documentGraph;
  if (!graph || graph.status !== "ready") return graph;
  const { layers, objects, instances, materials, ifc } = graph;
  return { status: "ready" as const, layers, objects, instances, materials, ifc };
}

export interface PluginScene {
  readonly worldUnits: "m";
  readonly displayUnits: RhinoUnitSystem;
  /** Detached model IDs, layer, placement and finish overrides. No file handles or live Three objects. */
  readonly assetInstances?: readonly import("../tomoAsset/archive").Instance[];
  readonly meshes: readonly TriMeshData[];
  readonly bounds: { min: Pt; max: Pt } | null;
  readonly layers: readonly LayerState[];
  readonly archPropsMap: Readonly<Record<string, ArchObjectProps>>;
  readonly sun?: { site: Solar; angles: ReturnType<typeof position> };
  readonly native?: Pick<KernelReadProjectionV2, "documentId" | "revision" | "unavailable"> & {
    metadata?: (NativeMetadata & { status: "ready" }) | { status: "unavailable"; code: string };
  };
}

function bounds(meshes: readonly TriMeshData[] | null | undefined): PluginScene["bounds"] {
  if (!Array.isArray(meshes)) return null;
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  let hasFinite = false;
  for (const mesh of meshes) {
    if (!mesh || !Array.isArray((mesh as { positions?: unknown }).positions)) continue;
    const positions = (mesh as { positions: unknown[] }).positions;
    for (const point of positions) {
      if (!Array.isArray(point)) continue;
      const x = point[0], y = point[1], z = point[2];
      if (typeof x !== "number" || typeof y !== "number" || typeof z !== "number") continue;
      if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) continue;
      min[0] = Math.min(min[0], x);
      min[1] = Math.min(min[1], y);
      min[2] = Math.min(min[2], z);
      max[0] = Math.max(max[0], x);
      max[1] = Math.max(max[1], y);
      max[2] = Math.max(max[2], z);
      hasFinite = true;
    }
  }
  return hasFinite ? { min, max } : null;
}

/** On-demand detached snapshot. Native display caches use their placement and instance transforms. */
export function readScene(ctx: PluginCommandContext): PluginScene {
  const safeCtx = ctx && typeof ctx === "object" ? ctx : null;
  const sceneSource = typeof safeCtx?.sceneSource === "function" ? safeCtx.sceneSource() : undefined;
  const src = sceneSource && typeof sceneSource === "object" && !Array.isArray(sceneSource) ? sceneSource : {};
  const layers = Array.isArray((src as { layers?: unknown }).layers) ? (src as { layers: LayerState[] }).layers : [];
  const hiddenRaw = Array.isArray((src as { hidden?: unknown }).hidden) ? (src as { hidden: unknown[] }).hidden : [];
  const hidden = hiddenRaw.filter((value): value is string => typeof value === "string");
  const displayUnits = (src as { displayUnits?: RhinoUnitSystem }).displayUnits ?? ("m" as RhinoUnitSystem);
  const lighting = (src as { lighting?: unknown }).lighting;
  const safeLighting = lighting && typeof lighting === "object" && !Array.isArray(lighting) ? lighting as Partial<RhinoOptionsState["render"]> & { physicalSun?: Solar } : {};
  const projection = (src as { projection?: KernelReadProjectionV2 }).projection;
  const excluded = new Set(hidden);
  const hiddenLayers = new Set(layers.filter(l => !!l && (l as { layerHidden?: unknown }).layerHidden).map(l => (l as { name?: unknown }).name).filter((name): name is string => typeof name === "string"));
  const native = exactLayoutGeometryV2(projection, hidden, []).meshes;
  const nativeList = Array.isArray(native) ? native : [];
  const ids = new Set(nativeList.map(m => (m && typeof m.id === "string" ? m.id : null)).filter((id): id is string => typeof id === "string"));
  const allMeshes = typeof safeCtx?.allMeshesNow === "function" ? safeCtx.allMeshesNow() : [];
  const ordinaryList = Array.isArray(allMeshes) ? allMeshes : [];
  const ordinary = ordinaryList.filter(m =>
    !!m && typeof m === "object" && !Array.isArray(m) &&
    !excluded.has((m as { id?: unknown }).id as string) &&
    !ids.has((m as { id?: unknown }).id as string) &&
    !hiddenLayers.has((m as { layer?: unknown }).layer as string));
  const meshes = [...structuredClone(ordinary), ...structuredClone(nativeList)];
  const site = safeLighting.physicalSun;
  const assets = sceneSource?.assets?.instances;
  const archProps = safeCtx?.archPropsMapRef?.current;
  return {
    worldUnits: "m", displayUnits, meshes, bounds: bounds(meshes),
    ...(assets?.length && { assetInstances: structuredClone(assets.filter(i => !hiddenLayers.has(i.layer))) }),
    layers: structuredClone(layers),
    archPropsMap: structuredClone(archProps && typeof archProps === "object" && !Array.isArray(archProps) ? archProps : {}) as Readonly<Record<string, ArchObjectProps>>,
    sun: site && typeof site === "object" ? { site: { ...site }, angles: position(site) } : undefined,
    native: projection && typeof projection === "object" && !Array.isArray(projection) ? {
      documentId: projection.documentId, revision: projection.revision,
      unavailable: structuredClone(projection.unavailable), metadata: structuredClone(metadata(projection)),
    } : undefined,
  };
}