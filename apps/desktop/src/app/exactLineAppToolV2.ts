import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import {useEffect,useMemo,useRef} from "react";
import {parseModelLength,type MeasurementUnit} from "../core/measurement";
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
  read(creation?:ExactLayerCreationV2):Context|undefined;
  readSession():InteractiveSessionState|null;
  setSession(next:InteractiveSessionState|null):void;
  observe(fn:()=>void):()=>void;
  id():string;
  execute(lease:ExactAuthoringLeaseV2,command:ExactLineCommandV2,creation?:ExactLayerCreationV2):Promise<KernelOutcome>;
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
    session:InteractiveSessionState;lease:ExactAuthoringLeaseV2;units:MeasurementUnit;
    live(current:Context|undefined):boolean;first?:CPlanePt;pending:boolean;creation?:ExactLayerCreationV2;
  };
  let active:Gesture|undefined;
  function clear(gesture:Gesture){
    if(active!==gesture)return;
    active=undefined;
    const host=ports();
    if(host.readSession()===gesture.session)host.setSession(null);
  }
  function isLive(gesture:Gesture){
    const host=ports();
    if(gesture.creation&&!gesture.creation.current()){host.report("info","Line: the active layer or document changed. No geometry changed.");clear(gesture);return false;}
    if(host.readSession()!==gesture.session||!gesture.live(host.read(gesture.creation))){clear(gesture);return false;}
    return true;
  }
  function present(gesture:Gesture,session:InteractiveSessionState){
    // A stale callback from a prior command step cannot authorize the next step.
    const staged:InteractiveSessionState={...session,exactDocumentText(raw:string){
      if(active!==gesture||gesture.session!==staged||gesture.pending||!isLive(gesture))return true;
      if(raw.length>2048||/[\r\n]/.test(raw)){ports().report("info","Line: enter a single coordinate triple.");return true;}
      const text=raw.trim(),relative=/^[r@]/i.test(text);
      const fields=text.replace(/^[wr@]\s*/i,"").split(",");
      const values=fields.map(field=>parseModelLength(field,gesture.units));
      if(fields.length!==3||values.some(value=>value===null)||(relative&&!gesture.first)){
        ports().report("info",relative&&!gesture.first?"Line: choose a start point before entering relative coordinates.":
          "Line: pick a point or enter world x,y,z (wX,Y,Z) or relative world offset rX,Y,Z. Length requires a verified direction.");
        return true;
      }
      const [x,y,z]=values as CPlanePt,base=relative?gesture.first!:[0,0,0];
      void acceptPoint(gesture,[base[0]!+x,base[1]!+y,base[2]!+z]);
      return true;
    }};
    gesture.session=staged;
    ports().setSession(staged);
    ports().report("info",staged.prompt);
  }
  async function acceptPoint(gesture:Gesture,point:CPlanePt){
    if(active!==gesture||gesture.pending||!isLive(gesture)||!finitePoint(point))return;
    const host=ports();
    if(!gesture.first){
      gesture.first=[...point];
      present(gesture,{...gesture.session,stepIndex:1,pickedPoints:[[...gesture.first]],prompt:"End of line:"});
      return;
    }
    const xyz=([x,y,z]:CPlanePt)=>({x,y,z});
    const cmd=exactLineFromWorldPointsV2(xyz(gesture.first),xyz(point),host.id());
    if(!cmd){host.report("info","Line: choose a different valid end point.");return;}
    gesture.pending=true;
    try{
      const result=await (gesture.creation?host.execute(gesture.lease,cmd,gesture.creation):host.execute(gesture.lease,cmd));
      if(result.kind==="published")host.report("result","Exact Line complete.");
      else if(result.kind==="quarantined")host.report("error","Line: kernel result could not be confirmed.");
      else host.report("info",result.kind==="rejected"&&result.message?"Line: "+result.message:"Line: exact gesture ended without a confirmed change.");
    }catch{
      host.report("error","Line: kernel result could not be confirmed.");
    }finally{
      clear(gesture);
    }
  }
  return {
    start(creation?:ExactLayerCreationV2){
      const host=ports(),context=host.read(creation);
      if(active||host.readSession()||!context){
        host.report("info","Line: use an unclipped model viewport and a writable exact layer.");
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
        viewportPointFrame:Object.freeze({plane:cplane,preset:"perspective",anyPane:true,basePlane:cplane})};
      active={session,lease,units,live,pending:false,creation};
      present(active,session);
    },
    cancel(){
      if(active&&!active.pending)clear(active);
    },
    reconcile(){
      const gesture=active;
      if(gesture&&!gesture.pending)isLive(gesture);
    },
    async point(point:CPlanePt,source?:InteractiveViewportPointSource){
      const gesture=active;
      if(!gesture||gesture.pending||!isLive(gesture))return;
      const current=ports().read(gesture.creation);
      if(!current||source?.session!==gesture.session||source.frame!==gesture.session.viewportPointFrame||
         source.generation!==current.frame.viewportGeneration)return;
      return acceptPoint(gesture,point);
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
