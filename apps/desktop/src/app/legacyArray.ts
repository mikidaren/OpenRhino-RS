import { linearPreviewFits } from "../rhino/linearArrayInteraction";
import type { ArchObjectProps, CurveData, TriMeshData } from "../types/blueprint";
import type { SubDCage } from "../core/geometry/subd";
import { cloneCurve, type Pt } from "../core/geometry/math";
import { polarCurve, type PolarTransform } from "../rhino/polarCopies";
import { affinePointTransform, placeMeshBuffers as transformMeshLocal } from "../core/geometry/meshPlacement";
import { translateCurve } from "../rhino/translateCurves";
import { cloneCopiedGroupsForStations } from "./groupCopy";
import type { ObjectGroup } from "./appHelpers";
import { clone, uid } from "./sceneHelpers";

const fail = (error:string) => ({ok:false as const,error});
const decimal = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i;

/** Legacy linear Count includes originals. Stage everything before taking one history snapshot. */
export function stageLegacyArray(
  options:Record<string,string>, meshes:TriMeshData[], curves:CurveData[],
  cages:ReadonlyMap<string,SubDCage>, props:Record<string,ArchObjectProps>, existing:Set<string>, requirePreview=false,
  groups?:readonly ObjectGroup[], activeEditGroupName?:string,
) {
  if (!meshes.length && !curves.length) return fail("Select editable objects first.");
  if (Object.keys(options).some(k=>!["Count","Step"].includes(k)))
    return fail("Use Count and Step=x,y,z for this linear array.");
  const count = Number(options.Count);
  if (!decimal.test(options.Count) || !Number.isInteger(count) || count<2 || count>1000)
    return fail("Count must be an integer from 2 to 1000, including the original.");
  const parts = (options.Step ?? "").split(",").map(s=>s.trim());
  if (parts.length===1) parts.push("0","0");
  const step = parts.map(Number);
  if (parts.length!==3 || !parts.every(s=>decimal.test(s)) ||
      step.some(v=>!Number.isFinite(v*(count-1))) || step.every(v=>v===0))
    return fail("Step must be a finite nonzero vector.");
  if (requirePreview && !linearPreviewFits(count, meshes, curves))
    return fail("Reduce the count or selection to preview every copy.");
  const offsets = Array.from({length:count-1},(_,i):Pt=>[step[0]*(i+1),step[1]*(i+1),step[2]*(i+1)]);
  return stageArrayOffsets(offsets,meshes,curves,cages,props,existing,groups,activeEditGroupName);
}

export function stageArrayOffsets(
  offsets:(Pt|PolarTransform)[], meshes:TriMeshData[], curves:CurveData[],
  cages:ReadonlyMap<string,SubDCage>, props:Record<string,ArchObjectProps>, existing:Set<string>,
  groups?:readonly ObjectGroup[], activeEditGroupName?:string,
) {
  const count = offsets.length+1;
  const points = curves.reduce((n,c)=>n+c.points.length,0) + meshes.reduce((n,m)=>
    n+m.positions.length+m.edges.length+(cages.get(m.id)?.vertices.length ?? 0),0);
  if ((count-1)*(meshes.length+curves.length)>5000 || (count-1)*points>1_000_000)
    return fail("Array too large. Reduce Count or the number of source objects.");
  const addedMeshes:TriMeshData[] = [], addedCurves:CurveData[] = [];
  const nextCages = new Map(cages), nextProps = {...props}, ids = new Set(existing);
  const fresh = (kind:string) => {
    let id = uid(kind);
    while (ids.has(id)) id = uid(kind);
    ids.add(id);
    return id;
  };
  for (let i=1;i<count;i++) {
    const item = offsets[i-1];
    const transform = Array.isArray(item) ? {translate:item} : item;
    for (const source of meshes) {
      const copy = transformMeshLocal(source,transform);
      copy.id = fresh("mesh");
      copy.name = source.name+"_Array_"+i;
      addedMeshes.push(copy);
      if (props[source.id]) nextProps[copy.id] = {...props[source.id]};
      const cage = cages.get(source.id);
      if (cage) {
        const next = clone(cage);
        next.name = copy.name;
        next.layer = copy.layer;
        next.color = [...copy.color];
        next.vertices = cage.vertices.map(affinePointTransform(transform));
        nextCages.set(copy.id,next);
      }
    }
    for (const source of curves) {
      const copy = Array.isArray(item) ? translateCurve(cloneCurve(source),item) : polarCurve(source,item);
      copy.id = fresh("crv");
      copy.name = (source.name || source.kind)+"_Array_"+i;
      addedCurves.push(copy);
    }
  }
  const nextGroups = groups?.length
    ? cloneCopiedGroupsForStations(
      groups,
      meshes.map(m=>m.id),
      curves.flatMap(c=>c.id?[c.id]:[]),
      addedMeshes.map(m=>m.id),
      addedCurves.flatMap(c=>c.id?[c.id]:[]),
      activeEditGroupName,
    )
    : undefined;
  return {ok:true as const,count,addedMeshes,addedCurves,subdCages:[...nextCages],archPropsMap:nextProps,...(nextGroups?{groups:nextGroups}:{})};
}
