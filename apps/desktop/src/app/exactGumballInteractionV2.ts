import {Euler, Quaternion, Vector3} from "three";
import type {GumballWorldDelta} from "../viewport/gumball";
import {mintExactBatchDestinationsV2,type ExactBatchSelectionV2} from "./exactBatchTargetsV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

export type ExactGumballSnapshotV2=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
export type ExactGumballSelectionV2=Readonly<{snapshot:ExactGumballSnapshotV2;selection:ExactBatchSelectionV2}>;
export type ExactGumballCommitV2=(snapshot:ExactGumballSnapshotV2)=>((delta:GumballWorldDelta)=>boolean)|undefined;
const xyz=([x,y,z]:readonly number[])=>({x,y,z});
const QUARTER=Math.PI/2, ROTATION_ROUNDOFF=16*Number.EPSILON;

/** Native rotation uses the actual world quaternion of the pointer preview.
 * Retain cardinal quarter-turn commands only for floating-point roundoff of
 * the exact cardinal orientation; all other orientations go to rotate_angle. */
export function batchTransform(delta:GumballWorldDelta) {
  if(![...delta.pivot,...delta.translate,...delta.rotateDeg,...delta.scale].every(Number.isFinite))return;
  if(delta.mode==="translate")return delta.translate.some(n=>Math.abs(n)>1e-12)
    ?{kind:"move",world_displacement:xyz(delta.translate)} as const:undefined;
  const world_pivot=xyz(delta.pivot);
  if(delta.mode==="rotate"){
    const [x,y,z]=delta.rotateDeg.map(n=>n*Math.PI/180);
    const q=delta.worldRotationQuaternion?new Quaternion(...delta.worldRotationQuaternion):
      new Quaternion().setFromEuler(new Euler(x,y,z,"ZYX"));
    const lengthSq=q.lengthSq();
    if(!Number.isFinite(lengthSq)||lengthSq<=1e-24)return;
    q.normalize();
    if(q.w<0)q.set(-q.x,-q.y,-q.z,-q.w);
    const v=new Vector3(q.x,q.y,q.z);
    const length=v.length();
    const angle=2*Math.atan2(length,q.w);
    if(!Number.isFinite(angle)||angle<=1e-12||!Number.isFinite(length)||length<=1e-12)return;
    v.divideScalar(length);
    const axis=v.toArray().findIndex((n,i)=>Math.abs(Math.abs(n)-1)<=ROTATION_ROUNDOFF&&v.toArray().every((other,j)=>j===i||Math.abs(other)<=ROTATION_ROUNDOFF));
    const turns=Math.round(angle/QUARTER);
    if(axis!==-1&&turns!==0&&Math.abs(angle-turns*QUARTER)<=ROTATION_ROUNDOFF)
      return {kind:"rotate",world_pivot,world_axis:xyz([0,1,2].map(i=>i===axis?1:0)),quarter_turns:turns*Math.sign(v.getComponent(axis))} as const;
    return {kind:"rotate_angle",world_pivot,world_axis:xyz(v.toArray()),radians:angle} as const;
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
  return (delta:GumballWorldDelta)=>{
    if(!active)return false;
    active=false;
    if(!current())return false;
    const transform=batchTransform(delta);
    if(!transform){
      reject(delta.mode==="rotate"?"rotation requires a finite, nonzero world orientation.":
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
