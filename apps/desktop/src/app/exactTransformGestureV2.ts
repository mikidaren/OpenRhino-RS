import {applyInteractivePoint,applyInteractiveTextInput,startInteractiveSession,type SessionStepOutcome} from "../rhino/interactive";
import type {TriMeshData,InteractiveSessionState,InteractiveViewportPointSource} from "../types/blueprint";
import {cplaneZAxis,type CPlanePt} from "../viewport/cplane";
import {prepareExactAppEditV2} from "./exactAppSessionV2";
import type {ExactEditResolutionV2} from "./exactEditV2";
import {transformGhostCenter} from "./exactTransformGhostV2";
import type {ExactMoveToolPortsV2} from "./exactMoveAppToolV2";

export type ExactTransformCommandV2 = Extract<ExactEditResolutionV2,{kind:"ready"}>["command"];
const names = new Set(["Copy","Rotate","Scale","Scale1D","Mirror"]);
export const isExactInteractiveTransformV2=(name:string)=>names.has(name);
export const normalizeExactTransformPointText=(raw:string)=>raw.trim()
  .replace(/^w(?=\s*[+-]?(?:\d|\.))/i,"")
  .replace(/^r(?=\s*[+-]?(?:\d|\.))/i,"@");

export function createExactTransformGestureV2(ports:()=>ExactMoveToolPortsV2){
  type Current=NonNullable<ReturnType<ExactMoveToolPortsV2["read"]>>;
  let active:{current:Current;session:InteractiveSessionState;pending:boolean}|undefined;
  const clear=()=>{
    const state=active;
    active=undefined;
    if(state&&ports().readSession()===state.session)ports().setSession(null);
  };
  function valid(state:NonNullable<typeof active>) {
    const now=ports().read(),before=state.current;
    return now?.frame.owner===before.frame.owner&&now.frame.documentId===before.frame.documentId&&
      now.frame.revision===before.frame.revision&&now.frame.viewportGeneration===before.frame.viewportGeneration&&
      now.frame.cplane===before.frame.cplane&&now.selection===before.selection&&now.units===before.units&&
      ports().readSession()===state.session;
  }
  function submit(name:string,state:NonNullable<typeof active>,run:()=>ReturnType<NonNullable<ExactMoveToolPortsV2["executeTransform"]>>){
    const host=ports();
    state.pending=true;
    void Promise.resolve().then(()=>valid(state)
      ? run()
      : {kind:"rejected",code:"staleGesture"} as const).then(result=>{
      if(active!==state)return;
      clear();
      if(result.kind==="published")host.report("result","Exact "+name+" complete.");
      else host.report("info",name+": no confirmed change.");
    }).catch(()=>{if(active===state){clear();host.report("error",name+": kernel result could not be confirmed.");}});
  }
  function publish(outcome:SessionStepOutcome){
    const state=active;
    if(!state||state.pending||!valid(state))return;
    const name=state.session.commandName;
    const host=ports(),action=outcome.transformAction;
    if(action?.kind==="copy"){
      const next=outcome.session;
      const ghost=state.session.exactGhostMesh;
      const points=(ghost?.positions.length??0)+(ghost?.edges.length??0);
      const cap=Math.max(1,Math.min(128,Math.floor(200_000/Math.max(1,points))-1));
      if(!next||next.pickedPoints.length>cap+1||!action.translate?.every(Number.isFinite)){
        host.report("info","Copy: preview capacity reached. Enter to confirm the staged positions.");return;
      }
      const target=next.pickedPoints[next.pickedPoints.length-1]!;
      if(state.session.pickedPoints.slice(1).some(p=>p.every((v,i)=>v===target[i]))){
        host.report("info","Copy: that position is already staged.");return;
      }
      state.session=next;
      host.setSession(next);
      host.report("info",`Copy: ${next.pickedPoints.length-1} positions staged. Enter to apply one edit.`);
      return;
    }
    if(!action){
      if(outcome.session){
        state.session=outcome.session;
        host.setSession(state.session);
      }else clear();
      if(outcome.logMessage)host.report("info",outcome.logMessage);
      return;
    }
    const xyz=(point:CPlanePt)=>point.map(x=>x+"m").join(",");
    const vector=(point:CPlanePt)=>point.join(",");
    const raw=action.copy?undefined:
      action.kind==="rotate"&&action.pivot&&action.rotateDegZ!==undefined
        ? `Angle=${action.rotateDegZ} Center=${xyz(action.pivot)} Axis=${vector(cplaneZAxis(state.current.frame.cplane))}`
        : action.kind==="scale"&&action.pivot&&action.scaleFactor!==undefined
        ? `Factor=${action.scaleFactor} Center=${xyz(action.pivot)}`
        : action.kind==="scale1d"&&action.pivot&&action.scaleAxis&&action.scaleFactor!==undefined
        ? `Factor=${action.scaleFactor} Center=${xyz(action.pivot)} Axis=${vector(action.scaleAxis)}`
        : action.kind==="mirror"&&action.mirrorOrigin&&action.mirrorNormal
        ? `Point=${xyz(action.mirrorOrigin)} Normal=${vector(action.mirrorNormal)}` : undefined;
    const current=state.current;
    const prepared=raw&&prepareExactAppEditV2(name,raw,current.units,current.binding,current.selection);
    if(!prepared||prepared.kind!=="ready"||!host.executeTransform){
      const reason=action.copy?"the native protocol does not support an atomic transform copy":
        prepared&&prepared.kind==="rejected"&&prepared.reason==="unsupportedWorldTransform"
          ?"this direction is not supported by the native transform" : "invalid or unsupported exact transform";
      host.report("info",name+": "+reason+". No geometry changed.");
      return;
    }
    const {revision,documentId}=current.frame;
    submit(name,state,()=>host.executeTransform!({revision,documentId},prepared.command));
  }
  return {
    start(name:string,ghost:TriMeshData,current:Current){
      const frame=current.frame;
      const session={
        ...startInteractiveSession(name,{},[current.selection.pick.bodyId]),exactGhostMesh:ghost,
        canFinishWithEnter:name==="Scale"||name==="Scale1D",
        viewportPointFrame:Object.freeze({plane:frame.cplane,preset:"perspective" as const}),
      };
      active={current,session,pending:false};
      ports().setSession(session);
      ports().report("info",session.prompt);
    },
    owns:()=>!!active,
    cancel(){if(!active?.pending)clear();},
    reconcile(){if(active&&!active.pending&&!valid(active))clear();},
    point(point:CPlanePt,source?:InteractiveViewportPointSource){
      const state=active;
      if(!state||state.pending||!valid(state)||!point.every(Number.isFinite)||
        source?.session!==state.session||source.frame!==state.session.viewportPointFrame||
        source.generation!==state.current.frame.viewportGeneration)return;
      publish(applyInteractivePoint(state.session,point,"Default",[],state.current.units));
    },
    text(raw:string,cursor:CPlanePt){
      const state=active;
      if(!state||state.pending||!valid(state)||!cursor.every(Number.isFinite))return;
      if(!raw.trim()&&state.session.commandName==="Copy"){
        const [base,...targets]=state.session.pickedPoints, host=ports(), run=host.executeCopies;
        if(!base||!targets.length||!run){host.report("info",state.session.prompt);return;}
        const deltas=targets.map(p=>[p[0]-base[0],p[1]-base[1],p[2]-base[2]] as CPlanePt);
        const {revision,documentId}=state.current.frame;
        submit("Copy",state,()=>run({revision,documentId},state.current.selection.pick.bodyId,deltas));
        return;
      }
      if(!raw.trim()&&!state.session.pickedPoints.length&&/^(Scale|Scale1D)$/.test(state.session.commandName)){
        const center=transformGhostCenter(state.session.exactGhostMesh);
        if(center)publish(applyInteractivePoint(state.session,center,"Default",[],state.current.units));
        return;
      }
      if(!raw.trim()){ports().report("info",state.session.prompt);return;}
      publish(applyInteractiveTextInput(state.session,normalizeExactTransformPointText(raw),cursor,"Default",[],state.current.units));
    },
  };
}
