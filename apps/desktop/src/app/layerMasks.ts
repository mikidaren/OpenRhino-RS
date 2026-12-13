import type { LayerState } from "./types";

type Marks = { meshIds: Set<string>; curveIds: Set<string> };
type Members = { meshIds: string[]; curveIds: string[] };
type Source = "layerHidden" | "layerLocked";

/** Modify only fresh transaction copies. The effective ID sets remain authoritative.
 * A layer owns just the additions it made, never pre-existing object marks. */
export function setLayerMask(layer: LayerState, key: Source, members: Members, marks: Marks, on: boolean) {
  const owned: Members = { meshIds: [], curveIds: [] };
  for (const kind of ["meshIds","curveIds"] as const) {
    const before = new Set(layer[key]?.[kind]);
    for (const id of members[kind]) {
      if (on) {
        if (!marks[kind].has(id) || before.has(id)) owned[kind].push(id);
        marks[kind].add(id);
      } else if (before.has(id)) marks[kind].delete(id);
    }
  }
  if (owned.meshIds.length || owned.curveIds.length) layer[key] = owned;
  else delete layer[key];
}

type Objects = readonly {id?: string; layer?: string}[];
/** Forget ownership on show/unlock, deletion, or reassignment. A mark that
 * survives a layer change stays protected as an object mark. */
export function trimLayerOwners(layers: LayerState[], meshes: Objects, curves: Objects,
  hiddenMeshes: string[], hiddenCurves: string[], lockedMeshes: string[], lockedCurves: string[]) {
  if (!layers.some(l => l.layerHidden || l.layerLocked)) return layers;
  const meshLayer = new Map(meshes.map(m=>[m.id,m.layer || "Default"]));
  const curveLayer = new Map(curves.map(c=>[c.id,c.layer || "Default"]));
  const live = {
    layerHidden:{meshIds:new Set(hiddenMeshes),curveIds:new Set(hiddenCurves)},
    layerLocked:{meshIds:new Set(lockedMeshes),curveIds:new Set(lockedCurves)},
  };
  let changed = false;
  const result = layers.map(layer=>{
    const next = {...layer};
    for(const key of ["layerHidden","layerLocked"] as const) {
      const owners = layer[key];
      if (!owners) continue;
      const meshIds = owners.meshIds.filter(id=>live[key].meshIds.has(id) && meshLayer.get(id)===layer.name);
      const curveIds = owners.curveIds.filter(id=>live[key].curveIds.has(id) && curveLayer.get(id)===layer.name);
      if (meshIds.length === owners.meshIds.length && curveIds.length === owners.curveIds.length && (meshIds.length || curveIds.length)) continue;
      changed = true;
      if (meshIds.length || curveIds.length) next[key]={meshIds,curveIds};
      else delete next[key];
    }
    return next;
  });
  return changed ? result : layers;
}
