import {createExactTransformGestureV2,isExactInteractiveTransformV2,normalizeExactTransformPointText,type ExactTransformCommandV2} from "./exactTransformGestureV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {applyInteractiveTextInput,startInteractiveSession} from "../rhino/interactive";
import {exactTransformGhostV2,transformGhostCenter} from "./exactTransformGhostV2";
import {useEffect,useMemo,useRef} from "react";
import type {MeasurementUnit} from "../core/measurement";
import type {InteractiveSessionState,InteractiveViewportPointSource} from "../types/blueprint";
import type {CPlanePt} from "../viewport/cplane";
import type {bindKernelViewportV2} from "./kernelViewportV2";
import type {ExactV2PickSelection} from "./exactAppSessionV2";
import {beginExactTwoPointMoveV2,type ExactMoveFrameV2,type ExactMoveSubmitV2} from "./exactTwoPointMoveV2";

type Report=(level:"info"|"error"|"result",message:string)=>void;
export type ExactMoveToolPortsV2={
  readFrame?():ExactMoveFrameV2|undefined;
  read():{binding:ReturnType<typeof bindKernelViewportV2>;selection:ExactV2PickSelection;frame:ExactMoveFrameV2;units:MeasurementUnit}|undefined;
  readSession():InteractiveSessionState|null;
  setSession(next:InteractiveSessionState|null):void;
  observe(fn:()=>void):()=>void;
  execute:ExactMoveSubmitV2;
  executeCopies?(lease:ExactAuthoringLeaseV2,bodyId:string,deltas:readonly CPlanePt[]):ReturnType<ExactMoveSubmitV2>;
  executeTransform?(lease:ExactAuthoringLeaseV2,command:ExactTransformCommandV2):ReturnType<ExactMoveSubmitV2>;
  report:Report;
};

export function createExactMoveAppToolV2(ports:()=>ExactMoveToolPortsV2){
  const transform=createExactTransformGestureV2(ports);
  type Gesture=NonNullable<ReturnType<typeof beginExactTwoPointMoveV2>>;
  let waiting:{frame:ExactMoveFrameV2;session:InteractiveSessionState}|undefined;
  const clearWaiting=()=>{
    const previous=waiting;
    waiting=undefined;
    if(previous&&ports().readSession()===previous.session)ports().setSession(null);
  };
  const waitingCurrent=()=>{
    const now=ports().readFrame?.(), before=waiting?.frame;
    return !!now&&!!before&&now.owner===before.owner&&now.documentId===before.documentId&&
      now.revision===before.revision&&now.viewportGeneration===before.viewportGeneration&&
      now.cplane===before.cplane&&ports().readSession()===waiting?.session;
  };
  let active:{gesture:Gesture;session:InteractiveSessionState}|undefined;
  const clear=(expected:NonNullable<typeof active>)=>{
    if(active!==expected)return;
    active=undefined;
    if(ports().readSession()===expected.session)ports().setSession(null);
  };
  const tool={
    accepts:isExactInteractiveTransformV2,
    text(raw:string,cursor:CPlanePt){
      if(waiting){
        if(!waitingCurrent()){clearWaiting();return true;}
        const current=ports().read();
        if(raw.trim()||!current||current.selection.intent!=="body"){
          ports().report("info",waiting.session.prompt);return true;
        }
        const name=waiting.session.commandName;
        clearWaiting();
        tool.start(name);
        return true;
      }
      if(transform.owns()){transform.text(raw,cursor);return true;}
      const pending=active,current=ports().read();
      if(!pending||!current||ports().readSession()!==pending.session)return false;
      const frame=pending.session.viewportPointFrame!;
      const source={session:pending.session,frame,generation:current.frame.viewportGeneration};
      const base=pending.session.pickedPoints[0];
      if(!base){
        const point=!raw.trim()?transformGhostCenter(pending.session.exactGhostMesh):
          applyInteractiveTextInput(pending.session,normalizeExactTransformPointText(raw),cursor,"Default",[],current.units)
            .session?.pickedPoints[0];
        if(point)void tool.point(point,source);
        else ports().report("info",pending.session.prompt);
        return true;
      }
      const outcome=applyInteractiveTextInput(pending.session,normalizeExactTransformPointText(raw),cursor,"Default",[],current.units);
      const delta=outcome.transformAction?.translate;
      if(delta)void tool.point([base[0]+delta[0],base[1]+delta[1],base[2]+delta[2]],source);
      else ports().report("info",outcome.logMessage??pending.session.prompt);
      return true;
    },
    start(name="Move"){
      const host=ports(),captured=host.read();
      if(name==="Copy"&&!host.executeCopies){host.report("info","Copy: atomic exact duplication is unavailable.");return;}
      if(active||waiting||transform.owns()||host.readSession())return;
      if(!captured||captured.selection.intent!=="body"){
        const frame=host.readFrame?.();
        if(!frame){host.report("info",name+": select one exact body in the single Perspective view.");return;}
        const session={...startInteractiveSession(name,{},[]),canFinishWithEnter:true,
          exactTransformPostSelect:waitingCurrent,
          prompt:name+": select one exact body, then press Enter."};
        waiting={frame,session};host.setSession(session);host.report("info",session.prompt);return;
      }
      if(isExactInteractiveTransformV2(name)){
        const owned=captured.selection.intent==="body"&&captured.binding.bodyEditSelection(captured.selection.pick);
        const cache=captured.binding.view.caches.find(c=>c.bodyId===captured.selection.pick.bodyId);
        if(!owned||!cache){host.report("info",name+": select a current exact body.");return;}
        transform.start(name,exactTransformGhostV2(cache),captured);return;
      }
      const sameUnits=()=>{const current=ports().read();return current?.units===captured.units?current:undefined;};
      const gesture=beginExactTwoPointMoveV2(captured.binding,sameUnits,(lease,command)=>ports().execute(lease,command));
      if(!gesture){host.report("info","Move: the exact selection is no longer current.");return;}
      const cache=captured.binding.view.caches.find(c=>c.bodyId===captured.selection.pick.bodyId);
      if(!cache){gesture.escape();host.report("info","Move: selected body has no current display.");return;}
      const session:InteractiveSessionState={commandName:"Move",stepIndex:0,prompt:"Point to move from:",options:{},pickedPoints:[],
        pickConstraint:{kind:"cplane"},canFinishWithEnter:true,selectedTargetIds:[],sourceCurve:null,
        exactGhostMesh:exactTransformGhostV2(cache),
        viewportPointFrame:Object.freeze({plane:captured.frame.cplane,preset:"perspective"})};
      active={gesture,session};
      host.setSession(session);
      host.report("info",session.prompt);
    },
    cancel(){
      clearWaiting();
      transform.cancel();
      const pending=active;
      if(pending&&pending.gesture.escape()!=="pending")clear(pending);
    },
    reconcile(){
      if(waiting&&!waitingCurrent())clearWaiting();
      transform.reconcile();
      const pending=active;
      if(!pending)return;
      if(ports().readSession()!==pending.session){
        if(pending.gesture.escape()!=="pending")clear(pending);
      }else if(pending.gesture.reconcile()==="closed")clear(pending);
    },
    async point(point:CPlanePt,source?:InteractiveViewportPointSource){
      if(transform.owns())return transform.point(point,source);
      const pending=active,host=ports(), current=host.read();
      if(!pending||host.readSession()!==pending.session)return;
      if(!current){
        if(pending.gesture.reconcile()==="closed")clear(pending);
        return;
      }
      if(source?.session!==pending.session||source.frame!==pending.session.viewportPointFrame||
         source.generation!==current.frame.viewportGeneration)return;
      const result=await pending.gesture.pick(current.frame,point);
      if(active!==pending)return;
      if(ports().readSession()!==pending.session){
        if(pending.gesture.state()!=="pending")clear(pending);
        return;
      }
      if(result.kind==="base"){
        pending.session={...pending.session,stepIndex:1,canFinishWithEnter:false,pickedPoints:[[...result.point]],prompt:"Point to move to:"};
        host.setSession(pending.session);
        host.report("info",pending.session.prompt);
      }else if(result.kind!=="pending"){
        if(result.kind==="invalid"){host.report("info","Move: choose a different valid snap point.");return;}
        clear(pending);
        if(result.kind==="published")host.report("result","Exact Move complete.");
        else if(result.kind==="quarantined"||result.kind==="unconfirmed")host.report("error","Move: kernel result could not be confirmed.");
        else host.report("info","Move: exact gesture ended without a confirmed change.");
      }
    },
  };
  return tool;
}

export function useExactMoveAppToolV2(ports:ExactMoveToolPortsV2){
  const live=useRef(ports);live.current=ports;
  const tool=useMemo(()=>createExactMoveAppToolV2(()=>live.current),[]);
  useEffect(()=>live.current.observe(tool.reconcile),[tool]);
  useEffect(()=>{tool.reconcile();});
  useEffect(()=>()=>tool.cancel(),[tool]);
  return tool;
}
