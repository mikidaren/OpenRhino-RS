import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import {useEffect,useMemo,useRef} from "react";
import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {InteractiveSessionState,InteractiveViewportPointSource} from "../types/blueprint";
import type {CPlanePt,CPlaneState} from "../viewport/cplane";
import type {createExactAuthoringV2,ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {pencilCoordinateInput,exactLineCoordinateV2,exactLineFromWorldPointsV2,type ExactLineCommandV2} from "./exactLineV2";
import type {ExactMoveFrameV2} from "./exactTwoPointMoveV2";

/** Exit or a later command revokes a pending asynchronous session bootstrap. */
export function createExactLineStartGateV2(){
  let current:object|undefined;
  return {
    request(){const ticket={};current=ticket;return ()=>current===ticket;},
    reset(){current=undefined;},
  };
}

type SurfaceMode="slopesplit"|"direction"|"ring"|"project"|"onsurface"|"splitface";
type RingCommand={type:"super_line_ring";id:string;point:ExactLineCommandV2["start"]};
type TraceCommand=(Omit<ExactLineCommandV2,"type">&{type:"super_line_project";split?:boolean;direction:ExactLineCommandV2["start"]}) | Omit<ExactLineCommandV2,"type">&{type:"super_line_trace";project:boolean} | (Omit<ExactLineCommandV2,"type">&{type:"super_line_split"});
const xyz=([x,y,z]:CPlanePt)=>({x,y,z});
function strokeCommand(start:CPlanePt,end:CPlanePt,id:string,mode?:SurfaceMode,direction?:CPlanePt){
  if(mode==="ring")return {type:"super_line_ring" as const,id,point:xyz(end)};
  const line=exactLineFromWorldPointsV2(xyz(start),xyz(end),id);
  if(!line)return;
  if(mode==="direction"||mode==="slopesplit")return direction?{...line,type:"super_line_project" as const,direction:xyz(direction),...(mode==="slopesplit"?{split:true}:{})}:undefined;
  if(mode==="splitface")return {...line,type:"super_line_split" as const};
  return mode?{...line,type:"super_line_trace" as const,project:mode==="project"}:line;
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
  captureLayerCreation?():ExactLayerCreationV2|{kind:"rejected";reason:string};
  hover?():CPlanePt|undefined;
  execute(lease:ExactAuthoringLeaseV2,command:RingCommand | TraceCommand | ExactLineCommandV2 | (Omit<ExactLineCommandV2,"type">&({type:"super_line"}|{type:"resize_super_line";previous:string})),creation?:ExactLayerCreationV2,instance?:string):Promise<KernelOutcome>;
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
    last?:{id:string;start:CPlanePt;cursor?:CPlanePt};
    mode?:SurfaceMode; direction?:CPlanePt; instance?:string; pencil:boolean; generation:number; origin?:CPlanePt; queue:CPlanePt[];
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
    const staged:InteractiveSessionState={...session,pencilSurfaceMode:gesture.mode,pencilDirectionReady:!!gesture.direction,...(gesture.instance?{pencilInstance:gesture.instance,prompt:"Linked block · "+session.prompt}:{}),exactDocumentText(raw:string){
      if(active!==gesture||gesture.session!==staged||gesture.pending||!isLive(gesture))return true;
      if(!raw.trim()){clear(gesture);return true;}
      const keyword=raw.trim().toLowerCase();
      if(!gesture.pencil&&(keyword==="u"||keyword==="undo")){
        if(gesture.first){
          gesture.first=undefined;
          present(gesture,{...staged,stepIndex:0,pickedPoints:[],prompt:"Start of line:"});
        }else ports().report("info","Line: nothing to undo.");
        return true;
      }
      const option=keyword==="环切"?"ring":keyword==="投影"?"project":keyword==="贴面"?"onsurface":keyword==="分面"?"splitface":keyword;
      if(gesture.pencil&&!gesture.instance&&(option==="slopesplit"||option==="direction"||option==="ring"||option==="project"||option==="onsurface"||option==="splitface")){
        gesture.mode=option;gesture.direction=undefined;
        gesture.last=undefined;
        if(option==="ring"&&gesture.first)void acceptPoint(gesture,gesture.first);
        else present(gesture,{...staged,prompt:option==="ring"?"Ring: pick cylinder station":option+(gesture.first?": end point":": start point")});
        return true;
      }
      if(gesture.first){
        const cursor=ports().hover?.(),length=parseModelLength(raw,gesture.units);
        const last=gesture.pencil?gesture.last:undefined;
        // Typing again with the pointer still at the drop location edits
        // that segment. A new hover direction dimensions the next one.
        if(last&&length!=null&&length>0&&(!cursor||cursor.every((x,i)=>x===gesture.first![i])||
            cursor.every((x,i)=>x===last.cursor?.[i]))){
          const delta=gesture.first.map((x,i)=>x-last.start[i]),span=Math.hypot(...delta);
          void acceptPoint(gesture,last.start.map((x,i)=>x+length*delta[i]/span) as CPlanePt,last);
          return true;
        }
        if(cursor&&length!=null&&length>0){
          const start=gesture.first,delta=cursor.map((x,i)=>x-start[i]),span=Math.hypot(...delta);
          if(span>0)void acceptPoint(gesture,start.map((x,i)=>x+length*delta[i]/span) as CPlanePt);
          else ports().report("info",(gesture.pencil?"SuperLine":"Line")+": point in the drawing direction.");
          return true;
        }
      }
      const input=gesture.pencil?pencilCoordinateInput(raw):raw;
      const parsed=exactLineCoordinateV2(input,gesture.units,gesture.first);
      if("error" in parsed)ports().report("info",parsed.error);
      else void acceptPoint(gesture,parsed.point);
      return true;
    }};
    if(gesture.pencil)staged.exactPencilReset=()=>{
      if(active!==gesture||gesture.pending||(!gesture.first&&!gesture.mode))return false;
      gesture.last=undefined;gesture.mode=undefined;gesture.direction=undefined;
      gesture.first=gesture.origin=undefined;
      present(gesture,{...staged,viewportPointFrame:Object.freeze({...staged.viewportPointFrame!}),stepIndex:0,pickedPoints:[],prompt:"SuperLine: start point"});
      return true;
    };
    if(gesture.pencil)staged.exactPencilDrag=async(start,end)=>{
      if(active!==gesture||gesture.session!==staged||gesture.pending||!isLive(gesture))return;
      if(gesture.mode==="ring")return acceptPoint(gesture,end);
      if(!gesture.first)await acceptPoint(gesture,start);
      await acceptPoint(gesture,end);
    };
    gesture.session=staged;
    ports().setSession(staged);
    ports().report("info",staged.prompt);
  }
  async function acceptPoint(gesture:Gesture,point:CPlanePt,resize?:Gesture["last"]){
    if(active!==gesture||gesture.pending||!isLive(gesture)||!finitePoint(point))return;
    const host=ports();
    if(!gesture.first&&gesture.mode!=="ring"){
      gesture.first=[...point];gesture.origin=[...point];
      present(gesture,{...gesture.session,stepIndex:1,pickedPoints:[[...gesture.first]],prompt:"End of line:"});
      return;
    }
    const start=resize?.start??gesture.first??point;
    if((gesture.mode==="direction"||gesture.mode==="slopesplit")&&!gesture.direction){
      const d:CPlanePt=[point[0]-start[0],point[1]-start[1],point[2]-start[2]];
      if(!Math.hypot(...d)){host.report("info","Pick a different direction point.");return;}
      gesture.direction=d;
      gesture.first=gesture.origin=undefined;
      present(gesture,{...gesture.session,stepIndex:0,pickedPoints:[],prompt:"Direction: source start"});
      return;
    }
    const cursor=host.hover?.();
    const cmd=strokeCommand(start,point,host.id(),gesture.mode,gesture.direction);
    if(!cmd){host.report("info","Line: choose a different valid end point.");return;}
    gesture.pending=true;
    try{
      const result=cmd.type!=="line"?await host.execute(gesture.lease,cmd,gesture.creation):gesture.instance
        ? await host.execute(gesture.lease,{...cmd,type:"super_line"},undefined,gesture.instance)
        : await (gesture.pencil?host.execute(gesture.lease,resize?{...cmd,type:"resize_super_line",previous:resize.id}:{...cmd,type:"super_line"},gesture.creation):gesture.creation?host.execute(gesture.lease,cmd,gesture.creation):host.execute(gesture.lease,cmd));
      if(gesture.pencil&&active===gesture&&host.readSession()===gesture.session){
        if(result.kind==="published"||result.kind==="unchanged"){
          const next=ports().read();
          if(!next||next.frame.documentId!==gesture.lease.documentId||next.frame.revision!==result.revision)return;
          const closed=!!gesture.mode||!!gesture.origin&&Math.hypot(...point.map((x,i)=>x-gesture.origin![i]))<=1e-9;
          gesture.mode=undefined;gesture.direction=undefined;
          gesture.last=closed||gesture.instance?undefined:result.kind==="published"?{id:cmd.id,start,cursor}:resize;
          gesture.first=closed?undefined:[...point];
          if(closed)gesture.origin=undefined;
          const binding=gesture.instance?undefined:ports().captureLayerCreation?.();
          if(binding?.kind==="rejected"){host.report("info",binding.reason);return;}
          gesture.creation=binding;
          gesture.lease={documentId:next.frame.documentId,revision:next.frame.revision};
          gesture.pending=false;
          present(gesture,{...gesture.session,stepIndex:closed?0:1,pickedPoints:closed?[]:[[...point]],prompt:closed?"SuperLine: start point":"SuperLine: next point"});
          while(gesture.queue.length&&!gesture.pending&&active===gesture)await acceptPoint(gesture,gesture.queue.shift()!);
          return;
        }
        if(result.kind==="rejected"&&gesture.live(ports().read(gesture.creation))){
          gesture.pending=false;gesture.queue=[];
          host.report("info",result.message??"SuperLine: choose another point.");
          return;
        }
      }
      if(result.kind==="published")host.report("result","Exact Line complete.");
      else if(result.kind==="quarantined")host.report("error","Line: kernel result could not be confirmed.");
      else host.report("info",result.kind==="rejected"&&result.message?"Line: "+result.message:"Line: exact gesture ended without a confirmed change.");
    }catch{
      host.report("error","Line: kernel result could not be confirmed.");
    }finally{
      if(gesture.pending)clear(gesture);
    }
  }
  return {
    start(creation?:ExactLayerCreationV2,pencil=false,buffered:CPlanePt[]=[],instance?:string){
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
        return f.owner===owner&&f.documentId===documentId&&f.revision===(pencil?active?.lease.revision:revision)&&
          f.viewportGeneration===viewportGeneration&&f.cplane===cplane&&!!values&&values.every((v,i)=>v===initial[i]);
      };
      const session:InteractiveSessionState={commandName:"Line",...(pencil?{sketchPencil:true}:{}),stepIndex:0,prompt:pencil?"SuperLine: start point":"Start of line:",options:{},pickedPoints:[],
        pickConstraint:{kind:"cplane"},canFinishWithEnter:false,selectedTargetIds:[],sourceCurve:null,
        viewportPointFrame:Object.freeze({plane:cplane,preset:"perspective",anyPane:true,basePlane:cplane})};
      active={session,lease,units,live,pending:false,creation,instance,pencil,generation:viewportGeneration,queue:[]};
      present(active,session);
      if(pencil&&buffered.length){
        const gesture=active;
        void (async()=>{
          for(const point of buffered){
            if(active!==gesture)return;
            await acceptPoint(gesture,point);
          }
        })();
      }
    },
    candidate(point:CPlanePt){
      const g=active;
      if(!g?.pencil||g.instance||(!g.first&&g.mode!=="ring")||g.pending||!isLive(g))return;
      const line=strokeCommand(g.first??point,point,ports().id(),g.mode,g.direction);
      if(!line)return;
      const command=line.type==="line"?{...line,type:"super_line" as const}:line;
      const prepared=g.creation?.wrap(command,g.lease);
      if(prepared?.kind==="rejected")return;
      return {lease:g.lease,command:prepared?.command??command};
    },
    cancel(){
      if(active&&(!active.pending||active.pencil))clear(active);
    },
    reconcile(){
      const gesture=active;
      if(gesture&&!gesture.pending)isLive(gesture);
    },
    async point(point:CPlanePt,source?:InteractiveViewportPointSource){
      const gesture=active;
      // React may still display the preceding step after the kernel publishes.
      // A pencil run shares one frame until reset, even across queued strokes.
      if(gesture?.pencil && source && source.frame===gesture.session.viewportPointFrame &&
         source.session.viewportPointFrame===source.frame && source.generation===gesture.generation &&
         ports().readSession()===gesture.session && finitePoint(point)){
        if(!gesture.pending)return acceptPoint(gesture,point);
        gesture.queue.push([...point]);return;
      }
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
