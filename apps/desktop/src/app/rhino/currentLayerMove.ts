import type { CurveData, TriMeshData } from "../../types/blueprint";
import type { DocSnapshot, LayerState } from "../types";

export type CurrentLayerScope = {
  target: string; newLayer?: LayerState; layers: readonly LayerState[];
  meshes: TriMeshData[]; curves: CurveData[];
  meshIds: readonly string[]; curveIds: readonly string[];
  blockedMeshes: ReadonlySet<string>; blockedCurves: ReadonlySet<string>;
  mixed: boolean;
};
type Patch = Partial<Pick<DocSnapshot,"sceneMeshes"|"sceneCurves"|"layers">>;
type Plan = {ok:false; reason:"selection"|"target"|"blocked"} | {ok:true; count:number; patch?:Patch};

/** Parse the raw argument, not the catalog's implicit Layer=Default.
 * Multi-word destinations require quotes; never consume only their first word. */
export function namedLayerTarget(raw:string, layers:readonly Pick<LayerState,"name">[]) {
  const match = /^(?:(?:Layer|LayerName|Name|Target|To|NewLayer)\s*=\s*)?(?:"([^"]+)"|'([^']+)'|([^\s"'=]+))$/i.exec(raw.trim());
  const name = (match?.[1] ?? match?.[2] ?? match?.[3] ?? "").trim();
  if (!name || /[\r\n\t]/.test(name)) return;
  const matches = layers.filter(l => l.name.toLowerCase() === name.toLowerCase());
  if (matches.length > 1) return;
  return {name: matches[0]?.name ?? name, create: matches.length === 0};
}

/** Only explicit ChangeLayer can propose a new destination. Never move a partial selection. */
export function stageCurrentLayerMove(s:CurrentLayerScope):Plan {
  if (s.mixed || (!s.meshIds.length && !s.curveIds.length)) return {ok:false,reason:"selection"};
  const layers = new Map<string,LayerState|null>();
  for (const layer of s.layers) layers.set(layer.name,layers.has(layer.name) ? null : layer);
  if (s.newLayer && (s.newLayer.name !== s.target || !s.target.trim() ||
      s.layers.some(l => l.name.toLowerCase() === s.target.toLowerCase()))) return {ok:false,reason:"target"};
  const target=s.newLayer ?? layers.get(s.target);
  if (!target || target.layerHidden || target.layerLocked) return {ok:false,reason:"target"};
  const mIds=new Set(s.meshIds), cIds=new Set(s.curveIds);
  if (mIds.size!==s.meshIds.length || cIds.size!==s.curveIds.length ||
      s.meshIds.some(id=>!id || cIds.has(id) || s.blockedMeshes.has(id)) ||
      s.curveIds.some(id=>!id || s.blockedCurves.has(id))) return {ok:false,reason:"blocked"};
  const seen=new Set<string>();
  const layerAllowed=(name:string|undefined)=>{
    const layer=name===undefined ? undefined : layers.get(name);
    return !!layer && !layer.layerHidden && !layer.layerLocked;
  };
  const movedMeshes=new Map<string,TriMeshData>(), movedCurves=new Map<string,CurveData>();
  for (const m of s.meshes) {
    if (cIds.has(m.id)) return {ok:false,reason:"blocked"};
    if (!mIds.has(m.id)) continue;
    if (seen.has(m.id) || !layerAllowed(m.layer)) return {ok:false,reason:"blocked"};
    seen.add(m.id);
    if (m.layer!==target.name) movedMeshes.set(m.id,{...m,layer:target.name});
  }
  for (const c of s.curves) {
    if (!c.id) continue;
    if (mIds.has(c.id)) return {ok:false,reason:"blocked"};
    if (!cIds.has(c.id)) continue;
    if (seen.has(c.id) || !layerAllowed(c.layer)) return {ok:false,reason:"blocked"};
    seen.add(c.id);
    if (c.layer!==target.name) movedCurves.set(c.id,{...c,layer:target.name});
  }
  if (seen.size!==mIds.size+cIds.size) return {ok:false,reason:"blocked"};
  const count=movedMeshes.size+movedCurves.size;
  if (!count) return {ok:true,count:0};
  const patch:Patch={};
  if (s.newLayer) patch.layers=[...s.layers,s.newLayer];
  if (movedMeshes.size) patch.sceneMeshes=s.meshes.map(m=>movedMeshes.get(m.id)??m);
  if (movedCurves.size) patch.sceneCurves=s.curves.map(c=>c.id ? movedCurves.get(c.id)??c : c);
  return {ok:true,count,patch};
}
