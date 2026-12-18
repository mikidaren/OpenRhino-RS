import {useEffect,useMemo,useRef} from "react";
import type {MeasurementUnit} from "../core/measurement";
import type {InteractiveSessionState,InteractiveViewportPointSource} from "../types/blueprint";
import type {CPlanePt} from "../viewport/cplane";
import type {bindKernelViewportV2} from "./kernelViewportV2";
import type {ExactV2PickSelection} from "./exactAppSessionV2";
import {beginExactTwoPointMoveV2,type ExactMoveFrameV2,type ExactMoveSubmitV2} from "./exactTwoPointMoveV2";

type Report=(level:"info"|"error"|"result",message:string)=>void;
export type ExactMoveToolPortsV2={
  read():{binding:ReturnType<typeof bindKernelViewportV2>;selection:ExactV2PickSelection;frame:ExactMoveFrameV2;units:MeasurementUnit}|undefined;
  readSession():InteractiveSessionState|null;
  setSession(next:InteractiveSessionState|null):void;
  observe(fn:()=>void):()=>void;
  execute:ExactMoveSubmitV2;
  report:Report;
};

export function createExactMoveAppToolV2(ports:()=>ExactMoveToolPortsV2){
  type Gesture=NonNullable<ReturnType<typeof beginExactTwoPointMoveV2>>;
  let active:{gesture:Gesture;session:InteractiveSessionState}|undefined;
  const clear=(expected:NonNullable<typeof active>)=>{
    if(active!==expected)return;
    active=undefined;
    if(ports().readSession()===expected.session)ports().setSession(null);
  };
  return {
    start(){
      const host=ports(),captured=host.read();
      if(active||host.readSession()||!captured){
        host.report("info","Move: select one exact body in the single Perspective view, then pick two points.");
        return;
      }
      const sameUnits=()=>{const current=ports().read();return current?.units===captured.units?current:undefined;};
      const gesture=beginExactTwoPointMoveV2(captured.binding,sameUnits,(lease,command)=>ports().execute(lease,command));
      if(!gesture){host.report("info","Move: the exact selection is no longer current.");return;}
      const session:InteractiveSessionState={commandName:"Move",stepIndex:0,prompt:"Point to move from:",options:{},pickedPoints:[],
        pickConstraint:{kind:"cplane"},canFinishWithEnter:false,selectedTargetIds:[],sourceCurve:null,
        viewportPointFrame:Object.freeze({plane:captured.frame.cplane,preset:"perspective"})};
      active={gesture,session};
      host.setSession(session);
      host.report("info",session.prompt);
    },
    cancel(){
      const pending=active;
      if(pending&&pending.gesture.escape()!=="pending")clear(pending);
    },
    reconcile(){
      const pending=active;
      if(!pending)return;
      if(ports().readSession()!==pending.session){
        if(pending.gesture.escape()!=="pending")clear(pending);
      }else if(pending.gesture.reconcile()==="closed")clear(pending);
    },
    async point(point:CPlanePt,source?:InteractiveViewportPointSource){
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
        pending.session={...pending.session,stepIndex:1,pickedPoints:[[...result.point]],prompt:"Point to move to:"};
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
}

export function useExactMoveAppToolV2(ports:ExactMoveToolPortsV2){
  const live=useRef(ports);live.current=ports;
  const tool=useMemo(()=>createExactMoveAppToolV2(()=>live.current),[]);
  useEffect(()=>live.current.observe(tool.reconcile),[tool]);
  useEffect(()=>{tool.reconcile();});
  useEffect(()=>()=>tool.cancel(),[tool]);
  return tool;
}
