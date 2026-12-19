import type { Tomo3DBlockDef,Tomo3DBlockInstance } from "../core/projectIO";
import type { GumballTransformDelta,TriMeshData } from "../types/blueprint";
import { affinePointTransform,placeMeshBuffers as transformMeshLocal } from "../core/geometry/meshPlacement";

type Pt=[number,number,number];
type Scene={blocks:Tomo3DBlockDef[];blockInstances:Tomo3DBlockInstance[];meshes:TriMeshData[]};
const fail=(error:string)=>({ok:false as const,error});
const valid=(p:Pt)=>p.length===3 && p.every(Number.isFinite);
function same(a:Pt,b:Pt) {
  return valid(a) && valid(b) && a.every((v,i)=>Math.abs(v-b[i]!)<=1e-9+32*Number.EPSILON*Math.max(Math.abs(v),Math.abs(b[i]!)));
}
function localPlacement(def:Tomo3DBlockDef,inst:Tomo3DBlockInstance){
  const s=inst.scale, p=def.basePoint;
  return affinePointTransform({pivot:p,scale:[s,s,s],rotateDeg:[0,0,inst.angleDeg],
    translate:[inst.insertion[0]-p[0],inst.insertion[1]-p[1],inst.insertion[2]-p[2]]});
}

/** Match App.mergeMeshList order, including the index fallback for triangle soup.
 * Compare, never apply an instance transform to already-world-space file geometry. */
function agrees(def:Tomo3DBlockDef,inst:Tomo3DBlockInstance,mesh:TriMeshData) {
  if (!valid(def.basePoint) || !valid(inst.insertion) || !Number.isFinite(inst.angleDeg) ||
      !Number.isFinite(inst.scale) || inst.scale<=0) return false;
  const world=localPlacement(def,inst);
  let vertex=0,edge=0,index=0;
  for (const m of def.meshes) {
    const base=vertex;
    for (const p of m.positions) {
      const q=mesh.positions[vertex++];
      if (!q || !valid(p) || !same(world(p),q)) return false;
    }
    for (const p of m.edges) {
      const q=mesh.edges[edge++];
      if (!q || !valid(p) || !same(world(p),q)) return false;
    }
    const n=m.indices.length||m.positions.length;
    if (!n || n%3) return false;
    for(let i=0;i<n;i++){
      const j=m.indices.length?m.indices[i]!:i;
      if(!Number.isInteger(j)||j<0||j>=m.positions.length||mesh.indices[index++]!==base+j) return false;
    }
  }
  return vertex>0 && vertex===mesh.positions.length && edge===mesh.edges.length && index===mesh.indices.length;
}

/** Narrow schema-v2 path: one whole merged mesh, translation, positive uniform
 * scale and world-Z rotation about any pivot. Never average unsupported axes.
 * Caller must publish both arrays in one document/history commit or neither. */
export function stageBlockPlacement<T extends Scene>(scene:T,id:string,delta:GumballTransformDelta,
  unavailable:ReadonlySet<string>=new Set()) {
  const instances=scene.blockInstances.filter(b=>b.id===id);
  const inst=instances[0];
  if (!id || !inst || instances.length!==1 || (inst.instanceId!==undefined && inst.instanceId!==id))
    return fail("Unknown or ambiguous block instance.");
  const defs=scene.blocks.filter(d=>d.name===inst.blockName);
  const def=defs[0], oid=inst.objectIds[0];
  if(!def || defs.length!==1 || def.curves.length || !oid || inst.objectIds.length!==1 ||
    (inst.memberIds && (inst.memberIds.length!==1 || inst.memberIds[0]!==oid)) ||
    scene.blockInstances.some(b=>b!==inst && (b.objectIds.includes(oid)||b.memberIds?.includes(oid))) ||
    unavailable.has(oid)) return fail("Select one unlocked whole mesh block with unique ownership.");
  const meshes=scene.meshes.filter(m=>m.id===oid), m=meshes[0];
  if(!m || meshes.length!==1 || !agrees(def,inst,m))
    return fail("Stored world geometry does not match its definition and placement. Original retained.");
  const s=delta.scale[0];
  if(delta.copy || delta.scaleMatrix || ![delta.scale,delta.translate,delta.rotateDeg,delta.pivot].every(valid) ||
      s<=0 || delta.scale.some(v=>v!==s) || delta.rotateDeg[0]!==0 || delta.rotateDeg[1]!==0)
    return fail("This block supports only translation, world-Z rotation and positive uniform scale.");
  const moved={...inst,insertion:affinePointTransform(delta)(inst.insertion),
    scale:inst.scale*s,angleDeg:inst.angleDeg+delta.rotateDeg[2]};
  const shape=transformMeshLocal(m,delta);
  const mesh={...m,positions:shape.positions,edges:shape.edges,normals:shape.normals};
  if (!agrees(def,moved,mesh) || !mesh.normals.every(valid)) return fail("Placement could not be reproduced.");
  return {ok:true as const,next:{...scene,meshes:scene.meshes.map(v=>v===m?mesh:v),
    blockInstances:scene.blockInstances.map(b=>b===inst?moved:b)}};
}
