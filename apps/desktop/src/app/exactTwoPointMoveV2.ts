import type {CPlaneState} from "../viewport/cplane";
import type {createExactAuthoringV2,ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {resolveExactAppTargetV2,type ExactV2PickSelection} from "./exactAppSessionV2";
import {exactEditV2Command,type ExactEditResolutionV2} from "./exactEditV2";
import type {bindKernelViewportV2} from "./kernelViewportV2";

type Point = readonly [number,number,number];
type MoveCommand = Extract<Extract<ExactEditResolutionV2,{kind:"ready"}>["command"],{type:"move"}>;
type KernelOutcome = Awaited<ReturnType<ReturnType<typeof createExactAuthoringV2>["execute"]>>;
export type ExactMoveSubmitV2 = (lease:ExactAuthoringLeaseV2,command:MoveCommand)=>Promise<KernelOutcome>;
type PickOutcome = KernelOutcome | {kind:"base";point:Point} |
  {kind:"invalid"|"revoked"|"pending"|"closed"|"unconfirmed"};

export type ExactMoveFrameV2 = ExactAuthoringLeaseV2 & Readonly<{
  owner:object;
  viewportGeneration:number;
  cplane:CPlaneState;
  baseCPlane?:CPlaneState;
}>;
type Current = Readonly<{frame:ExactMoveFrameV2;selection:ExactV2PickSelection}>;

const point = (value:unknown):value is Point =>
  Array.isArray(value)&&value.length===3&&[value[0],value[1],value[2]].every(Number.isFinite);

function planeValues(plane:CPlaneState):number[]|undefined {
  if(!point(plane.origin)||!point(plane.xAxis)||!point(plane.yAxis))return;
  return [...plane.origin,...plane.xAxis,...plane.yAxis];
}

/** A captured, whole-body Rhino Move gesture. The caller supplies the frozen
 * frame that resolved each actual world-space hit and reports lifecycle
 * changes to reconcile(). Object snaps may be off the CPlane; the CPlane is
 * a provenance guard, not a second projection. No preview or mesh writes. */
export function beginExactTwoPointMoveV2(
  binding:ReturnType<typeof bindKernelViewportV2>,
  readCurrent:()=>Current|undefined,
  submit:ExactMoveSubmitV2,
) {
  const captured=readCurrent();
  if(!captured||captured.selection.intent!=="body")return;
  const {owner,documentId,revision,viewportGeneration,cplane}=captured.frame;
  const lease=Object.freeze({documentId,revision});
  const frame=planeValues(cplane),picked=resolveExactAppTargetV2(binding,captured.selection);
  if(!frame||!Number.isSafeInteger(viewportGeneration)||viewportGeneration<0||!picked||
     picked.authority.documentId!==documentId||picked.authority.revision!==revision)return;

  const sameFrame=(value:ExactMoveFrameV2)=>{
    const basis=planeValues(value.cplane);
    return value.owner===owner&&value.documentId===documentId&&value.revision===revision&&
      value.viewportGeneration===viewportGeneration&&value.cplane===cplane&&
      !!basis&&basis.every((v,i)=>v===frame[i]);
  };
  const isLive=()=>{
    const state=readCurrent(),authority=binding.editAuthority();
    return state?.selection===captured.selection&&sameFrame(state.frame)&&
      authority?.documentId===documentId&&authority.revision===revision;
  };
  if(!isLive())return;

  let base:Point|undefined;
  let phase:"first"|"second"|"pending"|"closed"="first";
  return {
    state:()=>phase,
    reconcile(){
      if((phase==="first"||phase==="second")&&!isLive())phase="closed";
      return phase;
    },
    escape(){
      if(phase!=="pending")phase="closed";
      return phase;
    },
    async pick(hitFrame:ExactMoveFrameV2,world:unknown):Promise<PickOutcome>{
      if(phase==="pending"||phase==="closed")return {kind:phase};
      if(!isLive()){phase="closed";return {kind:"revoked"};}
      if(!point(world)||!sameFrame(hitFrame))return {kind:"invalid"};
      if(!base){
        base=Object.freeze([...world] as [number,number,number]);
        phase="second";
        return {kind:"base",point:base};
      }
      const x=world[0]-base[0],y=world[1]-base[1],z=world[2]-base[2];
      if(x===0&&y===0&&z===0)return {kind:"invalid"};
      const ready=exactEditV2Command({kind:"move",worldDisplacement:{x,y,z}},picked.targetSelection,picked.authority);
      if(ready.kind!=="ready"||ready.command.type!=="move")return {kind:"invalid"};
      phase="pending";
      try {return await submit(lease,ready.command);}
      catch {return {kind:"unconfirmed"};}
      finally {phase="closed";}
    },
  };
}
