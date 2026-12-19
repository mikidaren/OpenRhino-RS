import { createAiEditTransaction } from "./aiEditTransaction";
import { captureMeshTargets, type MeshTargetScope } from "./rhino/meshTargets";
import { affinePointTransform } from "../core/geometry/meshPlacement";
import { formatCoordinateTriple } from "../core/measurement";
import type { Pt } from "./types";

type MeshPatch = Pick<MeshTargetScope, "sceneMeshes">;
type Geometry = Pick<MeshTargetScope["sceneMeshes"][number], "positions" | "edges">;

function stageTranslation(source: Geometry, delta: Pt) {
  const axis=delta.findIndex(v=>v!==0);
  if(axis<0 || delta.some(v=>!Number.isFinite(v)) || source.positions.length<3) return null;
  const move=affinePointTransform({translate:delta});
  // A translation preserves topology and attributes. Stop if a large world
  // shift would round away the displacement or noticeably distort local detail.
  function translate(points: Pt[]) {
    const out:Pt[]=[];
    for(const p of points){
      if(p.length!==3 || p.some(v=>!Number.isFinite(v))) return null;
      const q=move(p);
      if(q.some((v,i)=>!Number.isFinite(v) ||
        Math.abs(v-delta[i]!-p[i]!)>Math.max(1e-9,8*Number.EPSILON*Math.abs(p[i]!))) ||
        q[axis]===p[axis]) return null;
      out.push(q);
    }
    return out;
  }
  const positions=translate(source.positions),edges=translate(source.edges);
  if(!positions || !edges) return null;
  const min:Pt=[Infinity,Infinity,Infinity],max:Pt=[-Infinity,-Infinity,-Infinity];
  for(const p of source.positions) for(let i=0;i<3;i++){
    min[i]=Math.min(min[i]!,p[i]!);
    max[i]=Math.max(max[i]!,p[i]!);
  }
  const center=min.map((x,i)=>x/2+max[i]!/2) as Pt;
  return { preview:["X","Y","Z"][axis]+" "+delta[axis]+" m · "+
    formatCoordinateTriple(center)+" → "+formatCoordinateTriple(move(center)), patch:{positions,edges} };
}

/** A loose mesh does not get the manual Move command's selection fallback
 * or history propagation. Use the existing strict document target resolver. */
export function prepareSelectedLooseMove(start:MeshTargetScope, delta:Pt,
  read:()=>MeshTargetScope|null, publish:(patch:MeshPatch)=>boolean) {
  if(start.selectedMeshIds.length!==1) return null;
  const lease=captureMeshTargets(start), source=lease?.picked[0];
  if(!lease || !source || start.layers.filter(layer=>layer.name===source.layer).length!==1) return null;
  const {positions,edges}=source;
  const current=()=>{
    const live=read();
    return live && live.selectedMeshIds===start.selectedMeshIds && lease.matches(live) &&
      source.positions===positions && source.edges===edges &&
      live.layers.filter(layer=>layer.name===source.layer).length===1 ? live : null;
  };
  const tx=createAiEditTransaction({
    readBinding(){
      const live=current();
      return live && {session:live.session,revision:live.revision,targetIds:live.selectedMeshIds};
    },
    readDraft:()=>({positions,edges}),
    commit(geometry:Geometry){
      const live=current();
      if(!live) return false;
      // Keep the same object ID, layer, authored normals, topology and all
      // metadata; only the two position buffers are replaced.
      return publish({sceneMeshes:live.sceneMeshes.map(m=>m===source ? {...m,...geometry} : m)});
    },
  });
  const plan=tx.begin()?.prepare(draft=>stageTranslation(draft,delta));
  if(!plan?.ok) return null;
  return {
    kind:"mesh" as const,
    name:source.name || "Mesh",
    preview:plan.preview,
    cancel:tx.invalidate,
    confirm:()=>tx.confirm(plan.ticket).ok,
  };
}
