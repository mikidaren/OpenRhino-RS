import {useEffect,useMemo,useRef} from "react";
import type {InteractiveSessionState,InteractiveViewportPointSource} from "../types/blueprint";
import type {CPlanePt,CPlaneState} from "../viewport/cplane";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactMoveFrameV2} from "./exactTwoPointMoveV2";
import {formatMeasurement,type MeasurementUnit} from "../core/measurement";
import {validAngleLegV2} from "./exactMeasurementV2";

type Report=(level:"info"|"error"|"result",message:string)=>void;
type Context=Readonly<{frame:ExactMoveFrameV2}>;
type WorldPoint=Readonly<{x:number;y:number;z:number}>;
export type ExactAnglePickIntentV2=Readonly<{
  kind:"angle";from1:WorldPoint;to1:WorldPoint;from2:WorldPoint;to2:WorldPoint;
}>;
export type ExactAngleToolPortsV2={
  read():Context|undefined;
  readSession():InteractiveSessionState|null;
  setSession(next:InteractiveSessionState|null):void;
  observe(fn:()=>void):()=>void;
  measure(lease:ExactAuthoringLeaseV2,intent:ExactAnglePickIntentV2,signal:AbortSignal):Promise<number|undefined>;
  measureDistance?(lease:ExactAuthoringLeaseV2,intent:{kind:"distance";start:WorldPoint;end:WorldPoint},signal:AbortSignal):Promise<number|undefined>;
  units?():MeasurementUnit;
  report:Report;
};

const prompts=["Start of first leg:","End of first leg:","Start of second leg:","End of second leg:"] as const;
const finitePoint=(p:readonly number[])=>p.length===3&&[p[0],p[1],p[2]].every(Number.isFinite);
const basis=(plane:CPlaneState)=>[plane.origin,plane.xAxis,plane.yAxis].every(finitePoint)
  ? [...plane.origin,...plane.xAxis,...plane.yAxis]:undefined;
const xyz=([x,y,z]:CPlanePt):WorldPoint=>Object.freeze({x,y,z});

/** Four distinct pick stages, not four required distinct coordinates. Rust
 * measures the directed legs; identical endpoints on either leg are refused.
 * No local angle computation or writes here. */
export function createExactAngleAppToolV2(ports:()=>ExactAngleToolPortsV2){
  type Gesture={
    session:InteractiveSessionState;lease:ExactAuthoringLeaseV2;
    live(c:Context|undefined):boolean;points:CPlanePt[];pending?:AbortController;
  };
  let active:Gesture|undefined;
  function clear(gesture:Gesture,abort=false){
    if(active!==gesture)return;
    active=undefined;
    if(abort)gesture.pending?.abort();
    const host=ports();
    if(host.readSession()===gesture.session)host.setSession(null);
  }
  function stillCurrent(g:Gesture){
    const host=ports();
    return active===g&&host.readSession()===g.session&&g.live(host.read());
  }
  return {
    start(name:"Angle"|"Distance"="Angle"){
      const host=ports(), context=host.read();
      if(active||host.readSession()||!context){
        host.report("info",name+": pick points in a model viewport.");
        return;
      }
      const {owner,documentId,revision,viewportGeneration,cplane}=context.frame, initial=basis(cplane);
      if(!initial||!documentId||!Number.isSafeInteger(revision)||revision<0||
         !Number.isSafeInteger(viewportGeneration)||viewportGeneration<0)return;
      const lease=Object.freeze({documentId,revision});
      const live=(c:Context|undefined)=>{
        if(!c)return false;
        const f=c.frame,values=basis(f.cplane);
        return f.owner===owner&&f.documentId===documentId&&f.revision===revision&&
          f.viewportGeneration===viewportGeneration&&f.cplane===cplane&&!!values&&values.every((v,i)=>v===initial[i]);
      };
      const session:InteractiveSessionState={commandName:name,stepIndex:0,prompt:name==="Distance"?"Start point:":prompts[0],options:{},pickedPoints:[],
        pickConstraint:{kind:"cplane"},canFinishWithEnter:false,selectedTargetIds:[],sourceCurve:null,
        viewportPointFrame:Object.freeze({plane:cplane,preset:"perspective",anyPane:true,basePlane:cplane})};
      active={session,lease,live,points:[]};
      host.setSession(session);
      host.report("info",session.prompt);
    },
    cancel(){if(active)clear(active,true);},
    reconcile(){
      const g=active,host=ports();
      // While the read is pending, ready/context may transiently disappear.
      if(g&&(host.readSession()!==g.session||(!g.pending&&!g.live(host.read()))))clear(g,true);
    },
    async point(point:CPlanePt,source?:InteractiveViewportPointSource){
      const g=active,host=ports();
      if(!g||g.pending)return;
      const current=host.read();
      if(host.readSession()!==g.session||!current||!g.live(current)){clear(g);return;}
      if(!finitePoint(point)||source?.session!==g.session||source.frame!==g.session.viewportPointFrame||
         source.generation!==current.frame.viewportGeneration)return;
      if(g.session.commandName==="Angle"&&g.points.length%2===1&&!validAngleLegV2(xyz(g.points[g.points.length-1]),xyz(point))){
        host.report("info","Angle: choose a different finite endpoint for this leg.");return;
      }
      g.points.push([...point]);
      const distance=g.session.commandName==="Distance";
      if(g.points.length<(distance?2:4)){
        g.session={...g.session,stepIndex:g.points.length,pickedPoints:g.points.map(p=>[...p]),prompt:distance?"End point:":prompts[g.points.length]};
        host.setSession(g.session);
        host.report("info",g.session.prompt);
        return;
      }

      const [from1,to1,from2,to2]=g.points.map(xyz);
      const abort=new AbortController();
      g.pending=abort;
      const refusal=()=>ports().report("error",g.session.commandName+": Rust could not measure the supplied points.");
      try{
        const degrees=distance?await host.measureDistance?.(g.lease,{kind:"distance",start:from1,end:to1},abort.signal):await host.measure(g.lease,Object.freeze({kind:"angle",from1,to1,from2,to2}),abort.signal);
        if(abort.signal.aborted||!stillCurrent(g))return;
        if(typeof degrees!=="number"||!Number.isFinite(degrees)||degrees<0||(!distance&&degrees>180)){refusal();return;}
        ports().report("result",distance?"Exact Distance: "+formatMeasurement(degrees,1,host.units?.()??"m"):"Exact Angle: "+degrees+"°.");
      }catch{
        if(!abort.signal.aborted&&stillCurrent(g))refusal();
      }finally{
        clear(g);
      }
    },
  };
}

export function useExactAngleAppToolV2(ports:ExactAngleToolPortsV2){
  const live=useRef(ports);live.current=ports;
  const tool=useMemo(()=>createExactAngleAppToolV2(()=>live.current),[]);
  useEffect(()=>live.current.observe(tool.reconcile),[tool]);
  useEffect(()=>{tool.reconcile();});
  useEffect(()=>()=>tool.cancel(),[tool]);
  return tool;
}
