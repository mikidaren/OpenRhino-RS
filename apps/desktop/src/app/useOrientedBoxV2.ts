import {useEffect,useMemo,useRef} from "react";
import type {MeasurementUnit} from "../core/measurement";
import {parseModelLength} from "../core/measurement";
import type {InteractiveSessionState,InteractiveViewportPointFrame,InteractiveViewportPointSource,CameraPreset} from "../types/blueprint";
import {viewportInteractionGeneration} from "../rhino/interactionPreference";
import {boxPlaneEquals,copyBoxPlane,primitiveBoxPlane,validBoxPlane,orientedBoxBase,orientedBoxCommand,boxChart,boxOffset,boxHeightPoint,boxTypedPoint} from "../rhino/orientedBoxGesture";
import {cplaneZAxis,WORLD_TOP_CPLANE,type CPlaneState,type CPlanePt as Pt} from "../viewport/cplane";
import type {createExactAppSessionV2} from "./exactAppSessionV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {M2Ghost} from "./m2ToolPortsV2";
import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import {CREATING_EXACT_GEOMETRY,slowExactCreationNotice} from "./slowExactCreationNotice";
import {createOrientedBoxDraftV2} from "./orientedBoxDraftV2";

type Operation=ReturnType<typeof createExactAppSessionV2>;
type Owner=NonNullable<ReturnType<Operation["active"]>>;
type Ports={
  operation:Operation;eligible():boolean;readSession():InteractiveSessionState|null;
  setSession(session:InteractiveSessionState|null):void;readPlane():CPlaneState;
  readPlaneVersion():number|undefined;readUnits():MeasurementUnit;
  readPreset():CameraPreset;single():boolean;modelAllowed():boolean;canStart():boolean;
  hoverPoint?:Pt;paint(ghost:M2Ghost|undefined):void;id():string;
  report(level:"info"|"error"|"result",message:string):void;committed():void;
};
type Start={plane:CPlaneState;rawPlane:CPlaneState;units:MeasurementUnit;valid():boolean;creation?:ExactLayerCreationV2};

/** Native-backed Box picker for non-WorldTop construction planes only. */
export function createOrientedBoxToolV2(ports:()=>Ports) {
  type Gesture={
    plane:CPlaneState;raw:CPlaneState;frame:InteractiveViewportPointFrame;session:InteractiveSessionState;units:MeasurementUnit;
    creation?:ExactLayerCreationV2;hostValid():boolean;owner?:Owner;lease?:ExactAuthoringLeaseV2;opening:Promise<void>;
    points:Pt[];center:boolean;pendingLength?:number;id:string;pending:boolean;committing:boolean;lastHover?:Pt;
    draft:ReturnType<typeof createOrientedBoxDraftV2>;
  };
  let active:Gesture|undefined;
  function current(g:Gesture,ready=true) {
    const p=ports(),lease=p.operation.current();
    return active===g&&p.readSession()===g.session&&g.hostValid()&&(!ready||
      !!g.owner&&!!g.lease&&p.operation.active()===g.owner&&lease?.documentId===g.lease.documentId&&lease.revision===g.lease.revision);
  }
  async function stop(g:Gesture){
    if(active!==g)return;
    const draining=g.draft.retire();active=undefined;
    const p=ports();if(p.readSession()===g.session)p.setSession(null);
    await draining;
  }
  function refuse(g:Gesture,message:string){ports().report("info",message);if(!current(g,false))void stop(g);}
  function present(g:Gesture){
    const step=g.points.length,plane=g.plane,b=g.points[1];
    const freeFirst=step===0&&boxPlaneEquals(g.raw,WORLD_TOP_CPLANE);
    const prompt=step===0?(g.center?"Center point of base:":"First corner of base:"):
      step===1?(g.pendingLength!==undefined?"Width of base (Enter for square):":"Other corner of base or local width depth:"):"Height along construction plane normal:";
    const s:InteractiveSessionState={commandName:"Box",stepIndex:step,prompt,options:{Center:g.center?"Yes":"No"},
      pickedPoints:g.points.map(p=>[...p]),pickConstraint:b?{kind:"surface-distance",basePoint:boxOffset(plane,g.points[0]!,boxChart(plane,g.points[0]!,b).u,boxChart(plane,g.points[0]!,b).v),axis:cplaneZAxis(plane)}:{kind:"cplane"},
      canFinishWithEnter:step===2||(step===1&&g.pendingLength!==undefined),selectedTargetIds:[],sourceCurve:null,exactBoxPlane:freeFirst?undefined:plane,viewportPointFrame:freeFirst?undefined:g.frame,
      exactDocumentCancel:()=>{if(active===g&&!g.committing)void stop(g);},
      exactDocumentPoint(point,source){
        if(g.session!==s||source?.session!==s||(!freeFirst&&source.frame!==g.frame)||source.generation!==viewportInteractionGeneration())return;
        if(freeFirst){g.plane=copyBoxPlane(primitiveBoxPlane(g.raw,source.pane??ports().readPreset(),true));g.frame={...g.frame,plane:g.plane};}
        void accept(g,point);
      },
      exactDocumentText(raw){if(active===g&&g.session===s&&!g.pending&&current(g,false))text(g,raw);return true;},
      exactDocumentFinish(){if(g.session===s&&!g.pending&&current(g,false))text(g,"");},
    };
    g.session=s;g.lastHover=ports().hoverPoint;ports().setSession(s);ports().report("info",prompt);
  }
  function text(g:Gesture,raw:string){
    const s=raw.trim(),step=g.points.length;
    if(/^(u|undo)$/i.test(s)){
      if(step===1&&g.pendingLength!==undefined){g.pendingLength=undefined;present(g);return;}
      if(step){g.points.pop();g.draft.hover(undefined);present(g);}return;
    }
    const center=/^center(?:\s*=\s*(yes|no))?$/i.exec(s);
    if(center&&step===0){g.center=center[1]?.toLowerCase()!=="no";present(g);return;}
    if(step===2){
      const a=g.points[0]!,b=g.points[1]!,base=orientedBoxBase(g.plane,a,b,g.center);
      const length=s?parseModelLength(s,g.units):base?.width;
      if(length===null||length===undefined||!Number.isFinite(length)||Math.abs(length)<=1e-12){
        refuse(g,"Box: enter a nonzero signed height.");return;
      }
      void accept(g,boxHeightPoint(g.plane,a,length));return;
    }
    if(step===1&&g.pendingLength!==undefined){
      const w=s?parseModelLength(s,g.units):g.pendingLength;
      if(w===null||!Number.isFinite(w)||Math.abs(w)<=1e-12){
        refuse(g,"Box: enter a nonzero width.");return;
      }
      const l=g.pendingLength;g.pendingLength=undefined;
      void accept(g,boxOffset(g.plane,g.points[0]!,g.center?l/2:l,g.center?w/2:w));return;
    }
    const plane=step===0&&boxPlaneEquals(g.raw,WORLD_TOP_CPLANE)?
      copyBoxPlane(primitiveBoxPlane(g.raw,ports().readPreset(),true)):g.plane;
    const p=boxTypedPoint(plane,step===1?g.points[0]:undefined,s,g.units);
    if(!p&&step===1){
      const l=parseModelLength(s,g.units);
      if(l!==null&&Number.isFinite(l)&&Math.abs(l)>1e-12){g.pendingLength=l;present(g);return;}
    }
    if(!p){refuse(g,"Box: pick a point, enter a world coordinate triple or a local U V pair.");return;}
    if(step===0&&plane!==g.plane){g.plane=plane;g.frame={...g.frame,plane};}
    void accept(g,p);
  }
  async function accept(g:Gesture,p:Pt){
    if(g.pending||!current(g,false))return;
    if(!p.every(Number.isFinite)){refuse(g,"Box: choose a finite point.");return;}
    const [a,b]=g.points;
    if(a&&!b&&!orientedBoxBase(g.plane,a,p,g.center)){
      refuse(g,"Box: choose a corner with two nonzero dimensions on the base plane.");return;
    }
    if(!a||!b){g.pendingLength=undefined;g.points.push([...p]);present(g);return;}
    const cmd=orientedBoxCommand(g.plane,a,b,p,g.center,g.id);
    if(!cmd){refuse(g,"Box: choose a nonzero height along the construction plane normal.");return;}
    g.pending=true;
    const clearNotice=slowExactCreationNotice(()=>current(g,false),()=>ports().report("info","Box: "+CREATING_EXACT_GEOMETRY));
    try {
      // Escape can still retire a queued final point until the native edit
      // actually dispatches. An in-flight commit is never replayed/cancelled.
      await g.draft.retire();await g.opening;
      if(active!==g)return;
      if(!current(g)||!g.owner?.controller.canSave()||!g.lease){
        ports().report("info","Box: stale exact placement. No geometry was created.");return;
      }
      const prepared=g.creation?.wrap(cmd,g.lease);
      if(prepared?.kind==="rejected"){ports().report("info","Box: "+prepared.reason);return;}
      g.committing=true;
      const r=await g.owner.controller.execute(g.lease,prepared?.command??cmd);
      if(r.kind==="published"){ports().committed();ports().report("result","Created exact Box.");}
      else ports().report("error","Box: "+r.kind+". No mesh fallback was used.");
    }catch{ports().report("error","Box: kernel result could not be confirmed.");}
    finally{clearNotice();await stop(g);}
  }
  return {
    start(start:Start){
      const p=ports(),raw=p.readPlane(),preset=p.readPreset(),version=p.readPlaneVersion(),epoch=viewportInteractionGeneration();
      if(active||p.readSession()||!p.modelAllowed()||!p.canStart()||!start.valid()||!validBoxPlane(start.plane)||
         (!p.operation.active()&&!p.eligible())){p.report("info","Box: invalid exact placement or unavailable isolated project.");return;}
      const plane=copyBoxPlane(start.plane),rawCopy=copyBoxPlane(raw),frame:InteractiveViewportPointFrame={
        plane,basePlane:raw,preset,anyPane:true};
      const gesture={} as Gesture;
      Object.assign(gesture,{plane,frame,raw,creation:start.creation,units:start.units,points:[],center:false,id:p.id(),pending:false,committing:false,
        hostValid:()=>{
          const q=ports();
          return start.valid()&&q.modelAllowed()&&q.readPlane()===raw&&boxPlaneEquals(q.readPlane(),rawCopy)&&
            q.readUnits()===start.units&&q.readPlaneVersion()===version&&
            viewportInteractionGeneration()===epoch;
        }});
      const g=active=gesture;
      g.draft=createOrientedBoxDraftV2({
        current:()=>current(g),
        paint:ghost=>{if(active===g)ports().paint(ghost);},
        async peek(command){
          if(!current(g)||!g.owner||!g.lease)return;
          const prepared=g.creation?.wrap(command,g.lease);
          if(prepared?.kind==="rejected")return;
          // A validated Default-layer capture can still return a bare Box.
          const r=prepared&&g.creation?.authored
            ?await g.owner.controller.peekLayerBox(g.lease,prepared.command)
            :await g.owner.controller.peekM2(g.lease,prepared?.command??command);
          if(!current(g)||r.kind!=="projection")return;
          const v=r.projection;return {lease:g.lease,bodies:v.caches,curves:v.curveCaches??[],points:v.pointCaches??[]};
        },
      });
      present(g);
      const original=p.operation.active(),lease=p.operation.current();
      g.opening=(async()=>{
        if(original){
          if(!lease||!original.controller.canSave())return;
          g.owner=original;g.lease=lease;
        }else{
          // Only the pre-request warmup is retryable. An actual open/edit is
          // not replayed just because its outcome is unknown.
          if(p.operation.warmup)await p.operation.warmup().catch(()=>{});
          const owner=await p.operation.ensure(()=>current(g,false)&&ports().eligible());
          if(!current(g,false))return;
          g.owner=owner;g.lease=p.operation.current();
        }
      })().then(()=>{
        if(active===g&&!current(g)){ports().report("info","Box: invalid exact placement or unavailable isolated project.");void stop(g);}
      },()=>{if(active===g)void stop(g);});
    },
    reconcile(){
      const g=active,p=ports();
      if(!g||g.pending)return;
      if(!current(g,false)){void stop(g);return;}
      const point=p.hoverPoint;
      if(g.points.length===2&&point&&point!==g.lastHover){
        g.lastHover=point;
        const cmd=orientedBoxCommand(g.plane,g.points[0]!,g.points[1]!,point,g.center,g.id);
        // Only a native preview from the pinned owner may be displayed.
        if(current(g))g.draft.hover(cmd);
      }
    },
    cancel(){if(active&&!active.committing)void stop(active);},
  };
}

export function useOrientedBoxV2(ports:Ports){
  const live=useRef(ports);live.current=ports;
  const tool=useMemo(()=>createOrientedBoxToolV2(()=>live.current),[]);
  useEffect(()=>{tool.reconcile();});
  useEffect(()=>()=>tool.cancel(),[tool]);
  return tool;
}
