import { Ray,Vector3 } from "three";
import type { SnapHit } from "../types/blueprint";
import type { DirectionScope } from "./rhinoPointModifiers";
import { surfaceDistancePoint } from "./surfaceDistancePoint";

type Pt=[number,number,number];
export type VisualInferenceLine={origin:Pt;reference:Pt;axis:Pt;kind:"extension"|"hover"};
type Line=VisualInferenceLine;
const commands=new Set(["Line","Polyline","Curve","InterpCrv"]);
export const VISUAL_LINE_DWELL_MS=1000;
const samePoint=(a:Pt,b:Pt)=>Math.hypot(a[0]-b[0],a[1]-b[1],a[2]-b[2])<=1e-8;
function base(scope:DirectionScope|undefined):Pt|undefined {
  const s=scope?.session;
  if(!s||!commands.has(s.commandName)||s.options.__selecting==="Yes"||s.pickConstraint.kind!=="cplane"||s.facePlane||s.exactCurveConstruction?.curveTarget)return;
  return s.pickedPoints[s.pickedPoints.length-1];
}
function line(origin:Pt,reference:Pt,kind:Line["kind"]):Line|undefined {
  const d=new Vector3(...reference).sub(new Vector3(...origin));
  const len=d.length();if(!Number.isFinite(len)||len<=1e-8)return;
  return {origin:[...origin],reference:[...reference],axis:d.divideScalar(len).toArray() as Pt,kind};
}
function sameScope(a:DirectionScope,b:DirectionScope|undefined){
  return b&&a.session===b.session&&a.pane===b.pane&&a.plane===b.plane&&a.revision===b.revision&&a.layout===b.layout;
}

/** A separate one-second line acquisition, leaving ordinary SmartTrack dwell unchanged. */
export function createVisualLineInference(host:{
  scope:()=>DirectionScope|undefined; schedule:(fn:()=>void,ms:number)=>ReturnType<typeof setTimeout>;
  cancel:(id:ReturnType<typeof setTimeout>)=>void; acquired:(line:Line)=>void;
}){
  let owner:DirectionScope|undefined,origin:Pt|undefined,step=-1;
  let pending:Pt|undefined,timer:ReturnType<typeof setTimeout>|undefined;
  let hovered:Line|undefined,extension:Line|undefined,shiftHeld=false;
  const cancelPending=()=>{if(timer!==undefined)host.cancel(timer);timer=undefined;pending=undefined;};
  const clear=()=>{const had=!!(hovered||extension);cancelPending();owner=undefined;origin=undefined;step=-1;hovered=extension=undefined;shiftHeld=false;return had;};
  const sync=(scope:DirectionScope|undefined)=>{
    const p=base(scope);
    if(!p||!scope){clear();return false;}
    if(!owner||!sameScope(owner,scope)||step!==scope.session.stepIndex||!origin||!samePoint(origin,p)){
      clear();owner=scope;origin=[...p];step=scope.session.stepIndex;
    }return true;
  };
  return {
    clear,cancelPending,releaseShift:()=>{extension=undefined;shiftHeld=false;},
    observe(scope:DirectionScope|undefined,snap:SnapHit|null){
      if(!sync(scope)||hovered||shiftHeld){cancelPending();return;}
      const p=snap&&snap.kind!=="Grid"?(snap.sourcePoint??snap.point):undefined;
      if(!p||!snap||samePoint(origin!,snap.point)||!line(origin!,p,"hover")){cancelPending();return;}
      if(pending&&samePoint(pending,p))return;
      cancelPending();pending=[...p];const selected=owner!,target=pending;
      timer=host.schedule(()=>{
        timer=undefined;
        if(!sameScope(selected,host.scope())||!sync(host.scope())||!pending||!samePoint(pending,target))return;
        pending=undefined;hovered=line(origin!,target,"hover");if(hovered)host.acquired(hovered);
      },VISUAL_LINE_DWELL_MS);
    },
    resolve(scope:DirectionScope|undefined,shift:boolean,ray:Ray,endpoints:()=>readonly Pt[]){
      if(!sync(scope))return undefined;
      if(!shift){extension=undefined;shiftHeld=false;}
      else if(!shiftHeld){
        shiftHeld=true;cancelPending();
        // At a vertex with several actual edges, lock the one whose infinite
        // model line is closest to the current view ray; never a screen axis.
        const candidates=endpoints().map(p=>line(origin!,p,"extension")).flatMap(l=>{
          if(!l)return [];const p=surfaceDistancePoint(l.origin,l.axis,ray);
          return p?[{l,d:ray.distanceToPoint(new Vector3(...p))}]:[];
        }).sort((a,b)=>a.d-b.d);
        extension=candidates[0]?.l;
      }
      const active=extension??hovered;
      return active?{line:active,point:surfaceDistancePoint(active.origin,active.axis,ray)}:undefined;
    },
  };
}
