import {Euler, Quaternion, Vector3} from "three";
import type {GumballWorldDelta} from "../viewport/gumball";
import {mintExactCopyDestinationsV2,type ExactBatchSelectionV2} from "./exactBatchTargetsV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactSubobjectSelectionV2,ExactTransformCommandV2} from "./exactTransformGestureV2";
import {exactSubobjectTransformCommandV2} from "./exactTransformGestureV2";
import {createSplitResultPreviewV2,type SplitPreviewPortV2} from "./splitResultPreviewV2";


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
  if(m){
    if(m.length!==9||!m.every(Number.isFinite))return;
    const maxAbs=Math.max(1,...m.map(Math.abs));
    const symTol=1e-9*maxAbs;
    if(Math.abs(m[1]-m[3])>symTol||Math.abs(m[2]-m[6])>symTol||Math.abs(m[5]-m[7])>symTol)return;
    const offDiagTol=1e-10*maxAbs;
    if(Math.abs(m[1])<=offDiagTol&&Math.abs(m[2])<=offDiagTol&&Math.abs(m[5])<=offDiagTol){
      const factors=[m[0],m[4],m[8]];
      if(!factors.every(n=>n>0)||!factors.some(n=>Math.abs(n-1)>1e-12))return;
      return {kind:"scale",world_pivot,factors:xyz(factors)} as const;
    }
    const D=[m[0]-1,m[1],m[2],m[3],m[4]-1,m[5],m[6],m[7],m[8]-1];
    const tr=D[0]+D[4]+D[8];
    const factor1d=1+tr;
    if(factor1d>0&&Math.abs(tr)>1e-12){
      const u=unitFromMaxRow(D);
      if(u){
        const errTol=1e-8*Math.max(1,Math.abs(tr));
        let ok=true;
        for(let i=0;i<3;i++)for(let j=0;j<3;j++)if(Math.abs(D[i*3+j]-tr*u[i]*u[j])>errTol){ok=false;break;}
        const proj=dot3(u,[D[0]*u[0]+D[1]*u[1]+D[2]*u[2],D[3]*u[0]+D[4]*u[1]+D[5]*u[2],D[6]*u[0]+D[7]*u[1]+D[8]*u[2]]);
        if(ok&&proj/tr>0)return {kind:"scale_axis",world_pivot,world_axis:xyz(u),factor:factor1d} as const;
      }
    }
    const s=tr/2;
    const factor2d=1+s;
    if(factor2d>0&&Math.abs(s)>1e-12){
      const E=[s-D[0],-D[1],-D[2],-D[3],s-D[4],-D[5],-D[6],-D[7],s-D[8]];
      const n=unitFromMaxRow(E);
      if(n){
        const errTol=1e-8*Math.max(1,Math.abs(s));
        let ok=true;
        for(let i=0;i<3;i++)for(let j=0;j<3;j++)if(Math.abs(E[i*3+j]-s*n[i]*n[j])>errTol){ok=false;break;}
        if(ok)return {kind:"scale_plane",world_pivot,world_normal:xyz(n),factor:factor2d} as const;
      }
    }
    return;
  }
  const factors=delta.scale;
  if(!factors.every(n=>n>0)||!factors.some(n=>Math.abs(n-1)>1e-12))return;
  return {kind:"scale",world_pivot,factors:xyz(factors)} as const;
}

function dot3(a:readonly [number,number,number],b:readonly [number,number,number]):number {
  return a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
}
function unitFromMaxRow(M:readonly number[]):[number,number,number]|undefined {
  let best:[number,number,number]|undefined,bestSq=0;
  for(let r=0;r<3;r++){
    const v:[number,number,number]=[M[r*3],M[r*3+1],M[r*3+2]];
    const sq=dot3(v,v);
    if(sq>bestSq){bestSq=sq;best=v;}
  }
  if(!best||bestSq<=1e-24)return;
  const len=Math.sqrt(bestSq);
  return [best[0]/len,best[1]/len,best[2]/len];
}

/** Pointer-down owns an exact revision and a whole selection. Only its first
 * live, nontrivial release can send a native history operation. */
export function beginExactGumballV2(selection:ExactBatchSelectionV2,view:KernelReadProjectionV2,current:()=>boolean,
    commit:(command:Readonly<Record<string,unknown>>)=>void,reject:(reason:string)=>void,mint?:Parameters<typeof mintExactCopyDestinationsV2>[3]) {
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
      const destinations=mintExactCopyDestinationsV2(selection,view,1,mint);
      if(destinations.length!==selection.targets.length){reject("native copy destination capacity exceeded.");return false;}
      commit({type:"copy_batch",copies:selection.targets.map((source,i)=>({source,destination:destinations[i]})),transform});
    }else commit({type:"transform_batch",targets:selection.targets,transform});
    return true;
  };
}

export type ExactSubobjectTransformDraftV2={sample(delta:GumballWorldDelta):void;finish(delta:GumballWorldDelta):void;cancel():void;current():boolean};

/** One current component set owns a detached native preview. Pause during
 * dragging to evaluate the exact deformation, coalesce late samples, and
 * confirm the identical typed packet once. There is no speculative write. */
export function beginExactSubobjectTransformV2(selection:ExactSubobjectSelectionV2,lease:ExactAuthoringLeaseV2,
    current:()=>boolean,ports:SplitPreviewPortV2,commit:(command:ExactTransformCommandV2)=>Promise<void>,
    retire:()=>void,allowNativeFaceCopy=false):ExactSubobjectTransformDraftV2|undefined{
  if(!current())return;
  const preview=createSplitResultPreviewV2({...ports,observeFrame:true});
  let active=true,finishing=false,timer:ReturnType<typeof setTimeout>|undefined;
  const live=()=>active&&current();
  // One immutable output identity throughout a native SubD face-copy drag:
  // native proposal and commit must describe the very same copied cage.
  const copyOutputId=allowNativeFaceCopy&&selection.pick.kind==="face"&&!selection.components?.length
    ?`subd_${crypto.randomUUID().slice(0,8)}`:undefined;
  const command=(delta:GumballWorldDelta)=>{
    if(delta.copy&&!copyOutputId)return;
    const transform=batchTransform(delta)??(delta.copy&&delta.mode==="translate"&&delta.translate.every(n=>n===0)
      ?{kind:"move" as const,world_displacement:{x:0,y:0,z:0}}:undefined);
    return transform&&exactSubobjectTransformCommandV2(selection,transform,delta.copy===true,copyOutputId);
  };
  function cancel(){if(!active)return;active=false;clearTimeout(timer);preview.clear();retire();}
  return {cancel,current:live,sample(delta){
    if(finishing||!live())return;
    clearTimeout(timer);const cmd=command(delta);
    if(!cmd){preview.clear();return;}
    // This is a real native draft and may be expensive. Do not start one
    // transaction per pointer event; the exact settled result is authoritative.
    timer=setTimeout(()=>{if(live()&&!finishing)preview.show(lease,cmd,[],live,true);},80);
  },finish(delta){
    if(finishing)return;
    if(!live()){cancel();return;}
    clearTimeout(timer);const cmd=command(delta);
    if(!cmd){cancel();return;}
    finishing=true;preview.confirm(lease,cmd,[],live);
    void(async()=>{
      try{
        await preview.settled();
        const frame=preview.frame();
        if(live()&&frame?.status==="pending")await frame.done;
        if(live()&&frame?.status!=="retired")await commit(cmd);
      }finally{cancel();}
    })();
  }};
}
