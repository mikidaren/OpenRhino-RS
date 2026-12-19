import { affinePointTransform } from "../core/geometry/meshPlacement";
import type { GumballTransformDelta } from "../types/blueprint";
import { stageBlockMoves } from "./blockMove";

type Scene = Parameters<typeof stageBlockMoves>[0];
const fail=(error:string)=>({ok:false as const,error});

/** Private candidate for one all-mesh, separate-slots owner. No Copy,
 * mixed selections or merged prefixes. No interaction or history writes. */
export function stageSeparatePlacement(scene:Scene, targets:string[], delta:GumballTransformDelta,
  unavailable:ReadonlySet<string>) {
  const selected=new Set(targets);
  const owners=scene.blockInstances.filter(b=>b.objectIds.some(id=>selected.has(id)));
  const owner=owners[0];
  const def=scene.blocks.find(d=>d.name===owner?.blockName);
  if(!owner || owners.length!==1 || targets.length<2 || selected.size!==targets.length ||
    owner.objectIds.length!==targets.length || !owner.objectIds.every(id=>selected.has(id)) ||
    !def || def.meshes.length!==targets.length || def.curves.length || def.meshes.some(m=>m.bakeSource))
    return fail("Select one complete separate mesh block.");
  const factor=delta.scale[0];
  if(delta.copy || delta.scaleMatrix || ![delta.pivot,delta.translate,delta.rotateDeg,delta.scale]
    .every(p=>p.length===3 && p.every(Number.isFinite)) || delta.rotateDeg[0]!==0 || delta.rotateDeg[1]!==0 ||
    factor<=0 || !delta.scale.every(s=>s===factor))
    return fail("Only world-Z rotation, translation and positive uniform scale are supported.");
  // Both checks use the existing per-slot stageBlockPlacement validation.
  // Check the source before computing a proposed placement: never repair stale geometry silently.
  const check=(s:Scene)=>stageBlockMoves(s,targets,[0,0,0],unavailable);
  const before=check(scene);
  if(!before.ok) return before;
  const point=affinePointTransform({pivot:delta.pivot,scale:delta.scale,rotateDeg:delta.rotateDeg,translate:delta.translate});
  const normal=affinePointTransform({rotateDeg:delta.rotateDeg});
  const moved={...owner,insertion:point(owner.insertion),scale:owner.scale*factor,angleDeg:owner.angleDeg+delta.rotateDeg[2]};
  const meshes=scene.meshes.slice();
  for(const [i,m] of scene.meshes.entries()){
    if(!selected.has(m.id)) continue;
    if(m.bakeSource || (m.normals.length && m.normals.length!==m.positions.length))
      return fail("Incompatible block member or normal count.");
    // A positive uniform scale does not change normal directions. Do not
    // recompute artist-authored normals from the shared triangle topology.
    const normals=delta.rotateDeg[2]===0 ? m.normals : m.normals.map(normal);
    if(normals.some(n=>n.length!==3 || !n.every(Number.isFinite))) return fail("Invalid member normal.");
    meshes[i]={...m,positions:m.positions.map(point),edges:m.edges.map(point),normals};
  }
  const next={...scene,meshes,blockInstances:scene.blockInstances.map(b=>b===owner ? moved : b)};
  const after=check(next);
  if(!after.ok) return after;
  return {ok:true as const,next};
}
