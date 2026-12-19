import {useEffect,useMemo,useRef} from "react";
import type {MeasurementUnit} from "../core/measurement";
import type {InteractiveSessionState,InteractiveViewportPointSource} from "../types/blueprint";
import type {CPlanePt,CPlaneState} from "../viewport/cplane";
import type {createExactAuthoringV2,ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {exactLineFromWorldPointsV2,type ExactLineCommandV2} from "./exactLineV2";
import type {ExactMoveFrameV2} from "./exactTwoPointMoveV2";

/** Exit or a later command revokes a pending asynchronous session bootstrap. */
export function createExactLineStartGateV2(){
  let current:object|undefined;
  return {
    request(){const ticket={};current=ticket;return ()=>current===ticket;},
    reset(){current=undefined;},
  };
}

type Report=(level:"info"|"error"|"result",message:string)=>void;
type KernelOutcome=Awaited<ReturnType<ReturnType<typeof createExactAuthoringV2>["execute"]>>;
type Context=Readonly<{frame:ExactMoveFrameV2;units:MeasurementUnit}>;
export type ExactLineToolPortsV2={
  read():Context|undefined;
  readSession():InteractiveSessionState|null;
  setSession(next:InteractiveSessionState|null):void;
  observe(fn:()=>void):()=>void;
  id():string;
  execute(lease:ExactAuthoringLeaseV2,command:ExactLineCommandV2):Promise<KernelOutcome>;
  report:Report;
};

function finitePoint(point:readonly number[]):boolean{
  return point.length===3&&[point[0],point[1],point[2]].every(Number.isFinite);
}
function basis(plane:CPlaneState){
  return [plane.origin,plane.xAxis,plane.yAxis].every(finitePoint)
    ? [...plane.origin,...plane.xAxis,...plane.yAxis]:undefined;
}

/** The frozen CPlane brands the source; a valid object snap can be off-plane. */
export function createExactLineAppToolV2(ports:()=>ExactLineToolPortsV2){
  type Gesture={
    session:InteractiveSessionState;lease:ExactAuthoringLeaseV2;
    live(current:Context|undefined):boolean;first?:CPlanePt;pending:boolean;
  };
  let active:Gesture|undefined;
  function clear(gesture:Gesture){
    if(active!==gesture)return;
    active=undefined;
    const host=ports();
    if(host.readSession()===gesture.session)host.setSession(null);
  }
  return {
    start(){
      const host=ports(),context=host.read();
      if(active||host.readSession()||!context){
        host.report("info","Line: pick two points in the single Perspective view.");
        return;
      }
      const {owner,documentId,revision,viewportGeneration,cplane}=context.frame,initial=basis(cplane),units=context.units;
      if(!initial||!documentId||!Number.isSafeInteger(revision)||revision<0||
         !Number.isSafeInteger(viewportGeneration)||viewportGeneration<0)return;
      const lease=Object.freeze({documentId,revision});
      const live=(current:Context|undefined)=>{
        if(!current||current.units!==units)return false;
        const f=current.frame,values=basis(f.cplane);
        return f.owner===owner&&f.documentId===documentId&&f.revision===revision&&
          f.viewportGeneration===viewportGeneration&&f.cplane===cplane&&!!values&&values.every((v,i)=>v===initial[i]);
      };
      const session:InteractiveSessionState={commandName:"Line",stepIndex:0,prompt:"Start of line:",options:{},pickedPoints:[],
        pickConstraint:{kind:"cplane"},canFinishWithEnter:false,selectedTargetIds:[],sourceCurve:null,
        viewportPointFrame:Object.freeze({plane:cplane,preset:"perspective"})};
      active={session,lease,live,pending:false};
      host.setSession(session);
      host.report("info",session.prompt);
    },
    cancel(){
      if(active&&!active.pending)clear(active);
    },
    reconcile(){
      const gesture=active,host=ports();
      if(gesture&&!gesture.pending&&(host.readSession()!==gesture.session||!gesture.live(host.read())))clear(gesture);
    },
    async point(point:CPlanePt,source?:InteractiveViewportPointSource){
      const gesture=active,host=ports();
      if(!gesture||gesture.pending)return;
      const current=host.read();
      if(host.readSession()!==gesture.session||!current||!gesture.live(current)){clear(gesture);return;}
      if(!finitePoint(point)||source?.session!==gesture.session||source.frame!==gesture.session.viewportPointFrame||
         source.generation!==current.frame.viewportGeneration)return;
      if(!gesture.first){
        gesture.first=[...point];
        gesture.session={...gesture.session,stepIndex:1,pickedPoints:[[...gesture.first]],prompt:"End of line:"};
        host.setSession(gesture.session);
        host.report("info",gesture.session.prompt);
        return;
      }
      const xyz=([x,y,z]:CPlanePt)=>({x,y,z});
      const cmd=exactLineFromWorldPointsV2(xyz(gesture.first),xyz(point),host.id());
      if(!cmd){host.report("info","Line: choose a different valid end point.");return;}
      gesture.pending=true;
      try{
        const result=await host.execute(gesture.lease,cmd);
        if(result.kind==="published")host.report("result","Exact Line complete.");
        else if(result.kind==="quarantined")host.report("error","Line: kernel result could not be confirmed.");
        else host.report("info","Line: exact gesture ended without a confirmed change.");
      }catch{
        host.report("error","Line: kernel result could not be confirmed.");
      }finally{
        clear(gesture);
      }
    },
  };
}

export function useExactLineAppToolV2(ports:ExactLineToolPortsV2){
  const live=useRef(ports);live.current=ports;
  const tool=useMemo(()=>createExactLineAppToolV2(()=>live.current),[]);
  useEffect(()=>live.current.observe(tool.reconcile),[tool]);
  useEffect(()=>{tool.reconcile();});
  useEffect(()=>()=>tool.cancel(),[tool]);
  return tool;
}
