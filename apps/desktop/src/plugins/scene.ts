import type { PluginCommandContext } from "../app/commands/pluginCommands";
import { exactLayoutGeometryV2 } from "../app/exactLayoutGeometryV2";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { LayerState, Pt } from "../app/types";
import type { ArchObjectProps, RhinoOptionsState, RhinoUnitSystem, TriMeshData } from "../types/blueprint";
import { position, type Solar } from "../render/solar";

export interface SceneSource {
  layers: readonly LayerState[];
  hidden: readonly string[];
  displayUnits: RhinoUnitSystem;
  lighting: Partial<RhinoOptionsState["render"]> & { physicalSun?: Solar };
  projection?: KernelReadProjectionV2;
}

type Graph = Extract<KernelReadProjectionV2["documentGraph"], { status: "ready" }>;
type NativeMetadata = Pick<Graph, "layers" | "objects" | "instances" | "materials" | "ifc">;

function metadata(view: KernelReadProjectionV2) {
  const graph = view.documentGraph;
  if (!graph || graph.status !== "ready") return graph;
  const { layers, objects, instances, materials, ifc } = graph;
  // Do not clone definitionViews or tessellation buffers a second time.
  return { status: "ready" as const, layers, objects, instances, materials, ifc };
}

export interface PluginScene {
  readonly worldUnits: "m";
  readonly displayUnits: RhinoUnitSystem;
  readonly meshes: readonly TriMeshData[];
  readonly bounds: { min: Pt; max: Pt } | null;
  readonly layers: readonly LayerState[];
  readonly archPropsMap: Readonly<Record<string, ArchObjectProps>>;
  readonly sun?: { site: Solar; angles: ReturnType<typeof position> };
  readonly native?: Pick<KernelReadProjectionV2, "documentId" | "revision" | "unavailable"> & {
    metadata?: (NativeMetadata & { status: "ready" }) | { status: "unavailable"; code: string };
  };
}

function bounds(meshes: readonly TriMeshData[]): PluginScene["bounds"] {
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  for (const mesh of meshes) {
    for (const point of mesh.positions) {
      for (let i = 0; i < 3; i++) {
        min[i] = Math.min(min[i], point[i]);
        max[i] = Math.max(max[i], point[i]);
      }
    }
  }
  return min[0] === Infinity ? null : { min, max };
}

/** On-demand detached snapshot. Native display caches use their placement and instance transforms. */
export function readScene(ctx: PluginCommandContext): PluginScene {
  const { layers, hidden, displayUnits, lighting, projection } = ctx.sceneSource();
  const excluded = new Set(hidden);
  const hiddenLayers = new Set(layers.filter(l => l.layerHidden).map(l => l.name));
  const native = exactLayoutGeometryV2(projection, hidden, []).meshes;
  const ids = new Set(native.map(m => m.id));
  const ordinary = ctx.allMeshesNow().filter(m => !excluded.has(m.id) && !ids.has(m.id) && !hiddenLayers.has(m.layer));
  const meshes = [...structuredClone(ordinary), ...native];
  const site = lighting.physicalSun;
  return {
    worldUnits: "m", displayUnits, meshes, bounds: bounds(meshes),
    layers: structuredClone(layers), archPropsMap: structuredClone(ctx.archPropsMapRef.current),
    sun: site && { site: { ...site }, angles: position(site) },
    native: projection && {
      documentId: projection.documentId, revision: projection.revision,
      unavailable: structuredClone(projection.unavailable), metadata: structuredClone(metadata(projection)),
    },
  };
}
