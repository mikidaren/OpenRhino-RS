import {Euler, Quaternion, Vector3} from "three";
import type {GumballTransformDelta} from "../types/blueprint";
import {mintExactBatchDestinationsV2,type ExactBatchSelectionV2} from "./exactBatchTargetsV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

export type ExactGumballSnapshotV2=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
export type ExactGumballSelectionV2=Readonly<{snapshot:ExactGumballSnapshotV2;selection:ExactBatchSelectionV2}>;
export type ExactGumballCommitV2=(snapshot:ExactGumballSnapshotV2)=>((delta:GumballTransformDelta)=>boolean)|undefined;
const xyz=([x,y,z]:readonly number[])=>({x,y,z});
const QUARTER=Math.PI/2;

export function snapExactGumballRotationV2(radians:number) {
  return Math.round(radians/QUARTER)*QUARTER;
}

/** Viewport rotation deltas use world Euler ZYX; native batches only certify
 * quarter turns about a cardinal world axis and diagonal world scales. */
function batchTransform(delta:GumballTransformDelta) {
  if(![...delta.pivot,...delta.translate,...delta.rotateDeg,...delta.scale].every(Number.isFinite))return;
  if(delta.mode==="translate")return delta.translate.some(n=>Math.abs(n)>1e-12)
    ?{kind:"move",world_displacement:xyz(delta.translate)} as const:undefined;
  const world_pivot=xyz(delta.pivot);
  if(delta.mode==="rotate"){
    const [x,y,z]=delta.rotateDeg.map(n=>n*Math.PI/180);
    const q=new Quaternion().setFromEuler(new Euler(x,y,z,"ZYX")).normalize();
    if(q.w<0)q.set(-q.x,-q.y,-q.z,-q.w);
    const v=new Vector3(q.x,q.y,q.z);
    const length=v.length();
    const angle=2*Math.atan2(length,q.w);
    const turns=Math.round(angle/QUARTER);
    if(!turns||!Number.isFinite(length)||Math.abs(angle-turns*QUARTER)>1e-8)return;
    v.divideScalar(length);
    const axis=v.toArray().findIndex(n=>Math.abs(n)>1-1e-10);
    if(axis<0||v.toArray().some((n,i)=>i!==axis&&Math.abs(n)>1e-10))return;
    return {kind:"rotate",world_pivot,world_axis:xyz([0,1,2].map(i=>i===axis?1:0)),
      quarter_turns:turns*Math.sign(v.getComponent(axis))} as const;
  }
  const m=delta.scaleMatrix;
  if(m&&(m.length!==9||!m.every(Number.isFinite)||
    m.some((n,i)=>i%4!==0&&Math.abs(n)>1e-10*Math.max(1,...m.map(Math.abs)))))return;
  const factors=m?[m[0],m[4],m[8]]:delta.scale;
  if(!factors.every(n=>n>0)||!factors.some(n=>Math.abs(n-1)>1e-12))return;
  return {kind:"scale",world_pivot,factors:xyz(factors)} as const;
}

/** Pointer-down owns an exact revision and a whole selection. Only its first
 * live, nontrivial release can send a native history operation. */
export function beginExactGumballV2(selection:ExactBatchSelectionV2,view:KernelReadProjectionV2,current:()=>boolean,
    commit:(command:Readonly<Record<string,unknown>>)=>void,reject:(reason:string)=>void,mint?:Parameters<typeof mintExactBatchDestinationsV2>[3]) {
  if(!selection.targets.length||!current())return;
  let active=true;
  return (delta:GumballTransformDelta)=>{
    if(!active)return false;
    active=false;
    if(!current())return false;
    const transform=batchTransform(delta);
    if(!transform){
      reject(delta.mode==="rotate"?"exact rotation requires a 90° increment about a world axis.":
        delta.mode==="scale"?"exact scaling requires positive factors along world axes.":
        "no finite, nonzero displacement.");
      return false;
    }
    if(delta.copy){
      const destinations=mintExactBatchDestinationsV2(selection,view,1,mint);
      if(destinations.length!==selection.targets.length)return false;
      commit({type:"copy_batch",copies:selection.targets.map((source,i)=>({source,destination:destinations[i]})),transform});
    }else commit({type:"transform_batch",targets:selection.targets,transform});
    return true;
  };
}
