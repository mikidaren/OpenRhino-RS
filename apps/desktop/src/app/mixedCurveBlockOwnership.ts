import type { CurveData,TriMeshData } from "../types/blueprint";
import { restoreBlockLinks,type BlockSnapshot } from "./blockTransaction";
import { stageCurveBlockMoves } from "./curveBlockMove";

type Geometry=Readonly<{sceneMeshes:TriMeshData[];sceneCurves:CurveData[]}>;
export type MixedCurveBlocks=Readonly<BlockSnapshot>;
export type CurveBlockWrite=Readonly<{blocks:MixedCurveBlocks;curves:CurveData[]}>;
export type MixedCurveBlockMove=Readonly<{instanceId:string;memberIds:readonly string[];delta:[number,number,number]}>;

function freeze<T>(value:T):T {
  const seen=new WeakSet<object>();
  function visit(node:unknown) {
    if (!node || typeof node!=="object" || seen.has(node)) return;
    seen.add(node);
    for (const child of Object.values(node)) visit(child);
    Object.freeze(node);
  }
  visit(value);
  return value;
}

function simpleCurve(curve:CurveData) {
  return Boolean(curve.id && !curve.bakeSource &&
    (curve.kind==="Line" ? curve.points.length===2 && !curve.closed :
      curve.kind==="Polyline" && curve.points.length>=2) &&
    curve.points.every(({x,y,z})=>[x,y,z].every(Number.isFinite)));
}

/** Only explicit, previously stored curve placements enroll. Reuse the
 * legacy block geometry check rather than treating cached curves as local definitions. */
export function admitCurveBlockOwnership(source:BlockSnapshot,scene:Geometry):CurveBlockWrite|undefined {
  const {blocks,blockInstances}=source;
  if (!blocks.length || !blockInstances.length ||
      blocks.some(def=>def.meshes.length || !def.curves.length || !def.curves.every(simpleCurve) ||
        def.basePoint.length!==3 || !def.basePoint.every(Number.isFinite) ||
        new Set(def.curves.map(curve=>curve.id)).size!==def.curves.length)) return;
  const links=restoreBlockLinks({blocks,blockInstances,...scene});
  if (!links.ok) return;
  const curves=new Map(scene.sceneCurves.map(curve=>[curve.id,curve]));
  const sceneIds=new Set([...scene.sceneMeshes.map(mesh=>mesh.id),...curves.keys()]);
  if (blockInstances.some(instance=>sceneIds.has(instance.id)) ||
      [...links.index.keys()].some(id=>!curves.has(id) || !simpleCurve(curves.get(id)!))) return;
  const check=stageCurveBlockMoves({blocks,blockInstances,curves:scene.sceneCurves,meshes:scene.sceneMeshes},
    [...links.index.keys()],[0,0,0],new Set());
  if (!check.ok) return;
  const curvesSnapshot=scene.sceneCurves.map(c=>c.id && links.index.has(c.id) ? freeze(structuredClone(c)) : c);
  Object.freeze(curvesSnapshot);
  return {blocks:freeze(structuredClone({blocks,blockInstances})),curves:curvesSnapshot};
}

export function detachCurveBlockPeers(curves:CurveData[],ownership:MixedCurveBlocks) {
  const members=new Set(ownership.blockInstances.flatMap(instance=>instance.objectIds));
  const next=curves.map(curve=>curve.id && members.has(curve.id) ? curve : structuredClone(curve));
  Object.freeze(next);
  return next;
}

/** An unrelated transaction may edit loose geometry, but cannot replace
 * even one owned curve or reuse a placement ID in the scene namespace. */
export function preservesCurveBlockOwnership(ownership:MixedCurveBlocks,before:Geometry,next:Geometry) {
  const priorCurves=new Map(before.sceneCurves.map(curve=>[curve.id,curve]));
  const curves=new Map(next.sceneCurves.map(curve=>[curve.id,curve]));
  const ids=new Set([...next.sceneMeshes.map(mesh=>mesh.id),...curves.keys()]);
  return ownership.blockInstances.every(instance=>!ids.has(instance.id) &&
    instance.objectIds.every(id=>curves.has(id) && curves.get(id)===priorCurves.get(id)));
}

export function stageOwnedCurveBlockMove(
  ownership:MixedCurveBlocks,scene:Geometry,input:MixedCurveBlockMove,unavailable:ReadonlySet<string>,
):CurveBlockWrite|undefined {
  const instance=ownership.blockInstances.find(block=>block.id===input.instanceId);
  const selected=new Set(input.memberIds);
  if (!instance || selected.size!==input.memberIds.length || selected.size!==instance.objectIds.length ||
      !instance.objectIds.every(id=>selected.has(id)) || input.delta.every(value=>value===0)) return;
  const moved=stageCurveBlockMoves({...ownership,meshes:scene.sceneMeshes,curves:scene.sceneCurves},
    input.memberIds,input.delta,unavailable);
  if (!moved.ok || moved.moved.size!==selected.size) return;
  const nextInstances=moved.instances.map(record=>record.id===instance.id ? freeze(record) : record);
  const curves=scene.sceneCurves.map(curve=>{
    const next=curve.id ? moved.moved.get(curve.id) : undefined;
    return next ? freeze(structuredClone(next)) : curve;
  });
  Object.freeze(nextInstances);
  Object.freeze(curves);
  return {blocks:Object.freeze({blocks:ownership.blocks,blockInstances:nextInstances}),curves};
}
