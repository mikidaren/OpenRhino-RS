import type { Source } from "../render/scene";
import type { Atmosphere } from "../render/atmosphere";
import type { SceneData, Visibility } from "./model";
import type { Instance } from "../tomoAsset/archive";

type Graph = Extract<NonNullable<NonNullable<Source["view"]>["documentGraph"]>, { status: "ready" }>;
type Binding = Pick<Graph["objects"][number], "material" | "material_source">;
type MeshFinish = Pick<Source["meshes"][number], "color" | "roughness" | "metalness" | "opacity">;
export type AssetLook = Pick<Instance, "color" | "finish" | "zones">;
export type DesignOption = {
  name: string;
  visibility: Visibility;
  atmosphere: Atmosphere;
  sky: NonNullable<SceneData["sky"]>;
  lights: NonNullable<SceneData["lights"]>;
  exposure: { ev: number; altitude: number; azimuth: number; shadowsEnabled?:boolean };
  bindings: Record<string, Binding>;
  layers: Record<string, Pick<Graph["layers"][number], "material" | "color">>;
  materials: Graph["materials"];
  meshes: Record<string, MeshFinish>;
  assets: Record<string, AssetLook>;
};

export function captureOption(
  source: Source,
  instances: readonly Instance[],
  state: Pick<DesignOption, "name" | "visibility" | "atmosphere" | "sky" | "lights" | "exposure">,
): DesignOption {
  const graph = source.view?.documentGraph;
  const g = graph?.status === "ready" ? graph : undefined;
  const bindings: Record<string, Binding> = {};
  if (g)
    for (const { id, material, material_source } of [...g.objects, ...g.instances])
      bindings[id] = { material, material_source };
  // Snapshot bindings only. Geometry, definition caches and transforms stay live.
  return structuredClone({
    ...state,
    bindings,
    layers: Object.fromEntries((g?.layers ?? []).map(({ id, material, color }) => [id, { material, color }])),
    materials: g?.materials ?? [],
    meshes: Object.fromEntries(
      source.meshes.map(({ id, color, metalness, roughness, opacity }) => [
        id,
        { color, metalness, roughness, opacity },
      ]),
    ),
    assets: Object.fromEntries(
      instances.map(({ key, color, finish, zones }) => [key, { color, finish, zones }]),
    ),
  });
}

export function projectOption(source: Source, option: DesignOption): Source {
  let view = source.view;
  const g = view?.documentGraph;
  if (view && g?.status === "ready") {
    const saved = new Set(option.materials.map((m) => m.id));
    view = {
      ...view,
      documentGraph: {
        ...g,
        layers: g.layers.map((l) => ({ ...l, ...option.layers[l.id] })),
        materials: [...option.materials, ...g.materials.filter((m) => !saved.has(m.id))],
        objects: g.objects.map((o) => ({ ...o, ...option.bindings[o.id] })),
        instances: g.instances.map((i) => ({ ...i, ...option.bindings[i.id] })),
      },
    };
  }
  const meshes = source.meshes.map((m) => ({ ...m, ...option.meshes[m.id] }));
  const { layers, objects } = option.visibility;
  const hidden = new Set(source.hidden);
  for (const m of meshes) {
    const visible = objects?.["item:" + m.id] ?? objects?.[m.id];
    const layer = m.layer ? (layers?.["tag:" + m.layer] ?? layers?.[m.layer]) : undefined;
    if (visible === false || layer === false) hidden.add(m.id);
    else if (visible) hidden.delete(m.id);
  }
  return { ...source, view, meshes, hidden: [...hidden], sceneVisibility: option.visibility };
}

export type Selection = { left?: string; right?: string };
export type OptionState = Selection & { items: DesignOption[] };
export function saveOption(state: OptionState, item: DesignOption): OptionState {
  return {
    items: state.items.some((o) => o.name === item.name)
      ? state.items.map((o) => (o.name === item.name ? item : o))
      : [...state.items, item],
  };
}
