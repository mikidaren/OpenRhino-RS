import {createExactAlignAppToolV2,type ExactAlignAppPortsV2} from "./exactAlignAppToolV2";
import {createSplitResultPreviewV2} from "./splitResultPreviewV2";
import {m2PreviewPlan} from "./m2PreviewV2";
import type {AlignCommandV2} from "./exactAlignToolV2";
import {createExactTransformGestureV2,isExactInteractiveTransformV2,sameExactTransformFrameV2,prepareExactExplicitTransformV2,exactBatchTransformCommandV2,resolveExactSubobjectSelectionV2,exactSubobjectTransformCommandV2,type ExactTransformCommandV2} from "./exactTransformGestureV2";
import {explicitMoveDelta} from "./exactMoveMillimetresV2";
import {explicitOptions} from "./exactTypedEditV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {startInteractiveSession} from "../rhino/interactive";
import {exactSelectionTransformGhostV2,exactSubobjectTransformGhostV2,exactSubobjectsTransformGhostV2,transformGhostCenter} from "./exactTransformGhostV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {useEffect,useMemo,useRef} from "react";
import type {MeasurementUnit} from "../core/measurement";
import type {InteractiveSessionState} from "../types/blueprint";
import type {CPlanePt} from "../viewport/cplane";
import type {bindKernelViewportV2} from "./kernelViewportV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {ExactMoveFrameV2,ExactMoveSubmitV2} from "./exactTwoPointMoveV2";

type Report=(level:"info"|"error"|"result",message:string)=>void;
type Snapshot=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
export type ExactMoveToolPortsV2={
  readFrame?():ExactMoveFrameV2|undefined;
  read():{binding:ReturnType<typeof bindKernelViewportV2>;selection:Snapshot;frame:ExactMoveFrameV2;units:MeasurementUnit}|undefined;
  readExplicit?():ReturnType<ExactMoveToolPortsV2["read"]>;
  readSession():InteractiveSessionState|null;
  setSession(next:InteractiveSessionState|null):void;
  observe(fn:()=>void):()=>void;
  execute(lease:ExactAuthoringLeaseV2,command:ExactTransformCommandV2|AlignCommandV2):ReturnType<ExactMoveSubmitV2>;
  executeCopies?(lease:ExactAuthoringLeaseV2,bodyId:string,deltas:readonly CPlanePt[]):ReturnType<ExactMoveSubmitV2>;
  report:Report;
};

export function createExactMoveAppToolV2(ports:()=>ExactAlignAppPortsV2){
  const align=createExactAlignAppToolV2(ports);
  const transform=createExactTransformGestureV2(ports);
  let pendingExplicit:{current():boolean}|undefined;
  const explicitPreview=createSplitResultPreviewV2({observeFrame:true,
    peek:async(...args)=>ports().alignPreview?.peek(...args),paint:ghost=>ports().alignPreview?.paint(ghost)});
  const clearExplicit=()=>{if(pendingExplicit){pendingExplicit=undefined;explicitPreview.clear();}};
  let waiting:{frame:ExactMoveFrameV2;session:InteractiveSessionState}|undefined;
  const clearWaiting=()=>{
    const previous=waiting;
    waiting=undefined;
    if(previous&&ports().readSession()===previous.session)ports().setSession(null);
  };
  const waitingCurrent=()=>{
    const now=ports().readFrame?.(), before=waiting?.frame;
    return !!before&&sameExactTransformFrameV2(before,now)&&ports().readSession()===waiting?.session;
  };
  const tool={
    accepts:(name:string)=>name==="Align"||isExactInteractiveTransformV2(name),
    async explicit(name:string,raw:string){
      if(name==="Align"){ports().report("info","Align: start Align, select objects, confirm, choose a mode, then pick a reference.");return;}
      const host=ports(),current=host.readExplicit?.()??host.read();
      if(waiting||transform.owns()||host.readSession()){host.report("info",name+": finish or Esc the active command first.");return;}
      const selection=current&&resolveExactBatchSelectionV2(current.selection,current.binding);
      const subobject=current&&!selection?resolveExactSubobjectSelectionV2(current.selection,current.binding):undefined;
      if(!current||(!selection&&!subobject)){host.report("info",name+": select objects or sub-objects before entering explicit parameters.");return;}
      const args=name==="Move"?explicitOptions(raw):null;
      const delta=args?.size===1?args.get("delta"):undefined;
      let command:ExactTransformCommandV2|undefined;
      if(selection&&delta){
        const move=explicitMoveDelta(delta,selection,current.binding.view,current.units);
        if(typeof move==="string"){host.report("info","Move: "+move+". No geometry changed.");return;}
        command=move;
      }else{
        const center=selection?transformGhostCenter(exactSelectionTransformGhostV2(selection,current.binding.view)):subobject?.center;
        const prepared=prepareExactExplicitTransformV2(name,raw,current.units,current.frame,center);
        if(typeof prepared==="string"){host.report("info",name+": "+prepared+". No geometry changed.");return;}
        command=selection
          ?exactBatchTransformCommandV2(selection,current.binding.view,prepared.transform,prepared.copy)
          :subobject&&exactSubobjectTransformCommandV2(subobject,prepared.transform,prepared.copy);
      }
      if(!command){host.report("info",subobject?.components?.length?name+": multiple sub-object copy is not supported. No geometry changed.":name+": native destination budget exceeded.");return;}
      const {documentId,revision}=current.frame,lease={documentId,revision};
      clearExplicit();
      let ticket:typeof pendingExplicit;
      if(host.alignPreview&&m2PreviewPlan(command)){
        const next={current(){
          const p=ports(),now=p.readExplicit?.()??p.read();
          return pendingExplicit===next&&!p.readSession()&&now?.selection===current.selection&&
            now.frame.owner===current.frame.owner&&now.frame.documentId===documentId&&now.frame.revision===revision&&
            now.frame.viewportGeneration===current.frame.viewportGeneration&&
            (!subobject||!!resolveExactSubobjectSelectionV2(now.selection,now.binding));
        }};
        ticket=pendingExplicit=next;
        // Complete text is already confirmation. Give its native result the
        // same frame opportunity as a picked edit, then write this exact packet.
        explicitPreview.confirm(lease,command,[],next.current);
        await explicitPreview.settled();
        const frame=explicitPreview.frame();
        if(next.current()&&frame?.status==="pending")await frame.done;
        if(!next.current()||frame?.status==="retired"){
          if(pendingExplicit===next)clearExplicit();
          return;
        }
      }
      try{
        const result=await host.execute(lease,command);
        if(result.kind==="published")host.report("result","Exact "+name+" complete.");
        else if(result.kind==="rejected")host.report("error",name+": native kernel refused this exact edit ("+(result.message??result.code)+"). No geometry changed.");
        else if(result.kind==="quarantined")host.report("error",name+": kernel result could not be confirmed.");
        else host.report("info",name+": no confirmed change.");
      }catch{host.report("error",name+": kernel result could not be confirmed.");}
      finally{if(ticket&&pendingExplicit===ticket)clearExplicit();}
    },
    text(raw:string,cursor:CPlanePt){
      if(align.owns())return align.text(raw);
      if(waiting){
        if(!waitingCurrent()){clearWaiting();return true;}
        const current=ports().read();
        if(raw.trim()||!current||(!resolveExactBatchSelectionV2(current.selection,current.binding)&&!resolveExactSubobjectSelectionV2(current.selection,current.binding))){
          ports().report("info",waiting.session.prompt);return true;
        }
        const {commandName:name,options:{__selecting:_,...options}}=waiting.session;
        clearWaiting();
        tool.start(name,options);
        return true;
      }
      if(!transform.owns())return false;
      void transform.text(raw,cursor);
      return true;
    },
    start(name="Move",options:InteractiveSessionState["options"]={}){
      const host=ports();clearExplicit();
      if(name==="Align"){if(Object.keys(options).length){host.report("info","Align: choose the alignment mode after confirming the objects.");return;}if(!waiting&&!transform.owns())align.start();return;}
      if(!isExactInteractiveTransformV2(name)|| waiting || transform.owns() || host.readSession())return;
      if(name==="ScaleNU"||name==="Scale3D"){
        host.report("info",name+": interactive three-axis reference picking is not available yet. Select whole exact objects and enter Factors=x,y,z Center=x,y,z (optional Copy=Yes). No geometry changed.");return;
      }
      const current=host.read(), selection=current&&resolveExactBatchSelectionV2(current.selection,current.binding);
      if(current&&selection){
        transform.start(name,exactSelectionTransformGhostV2(selection,current.binding.view),current,selection,options);
        return;
      }
      const subobject=current&&resolveExactSubobjectSelectionV2(current.selection,current.binding);
      if(current&&subobject){
        if(name==="Copy"&&subobject.components?.length){host.report("info","Copy: multiple sub-object extraction is not supported. No geometry changed.");return;}
        const cache=current.binding.view.caches.find(c=>c.bodyId===subobject.pick.bodyId);
        const ghost=subobject.components?exactSubobjectsTransformGhostV2(current.binding.view,subobject.components.map(c=>c.pick),subobject.center):
          exactSubobjectTransformGhostV2(cache,subobject.pick,subobject.center);
        transform.start(name,ghost,current,undefined,options,subobject);
        return;
      }
      const frame=host.readFrame?.();
      if(!frame){host.report("info",name+": switch to a model viewport to transform objects.");return;}
      const hasSub=!!(current?.selection.subObjects?.length||current?.selection.body?.intent==="subObject");
      const prompt=hasSub
        ? name+": current sub-object selection cannot be transformed. Reselect editable components, or press Esc and select whole objects."
        : name+": select objects (bodies, surfaces, curves, or points), then press Enter.";
      const session={...startInteractiveSession(name,options,[]),canFinishWithEnter:true,
        exactTransformPostSelect:waitingCurrent,prompt};
      waiting={frame,session};host.setSession(session);host.report("info",session.prompt);
    },
    cancel(){clearExplicit();align.cancel();clearWaiting();transform.cancel();},
    reconcile(){if(pendingExplicit&&!pendingExplicit.current())clearExplicit();align.reconcile();if(waiting&&!waitingCurrent())clearWaiting();transform.reconcile();},
    point:transform.point,
  };
  return tool;
}

export function useExactMoveAppToolV2(ports:ExactAlignAppPortsV2){
  const live=useRef(ports);live.current=ports;
  const tool=useMemo(()=>createExactMoveAppToolV2(()=>live.current),[]);
  useEffect(()=>live.current.observe(tool.reconcile),[tool]);
  useEffect(()=>{tool.reconcile();});
  useEffect(()=>()=>tool.cancel(),[tool]);
  return tool;
}
