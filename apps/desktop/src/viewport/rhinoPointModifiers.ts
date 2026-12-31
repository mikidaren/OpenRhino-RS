import { Ray,Vector3 } from "three";
import type { CameraPreset, InteractiveSessionState, ViewportLayout } from "../types/blueprint";
import { cplaneZAxis, type CPlaneState } from "./cplane";
import type { InteractionProfile } from "./interactionProfile";
import { surfaceDistancePoint } from "./surfaceDistancePoint";

type Pt=[number,number,number];
export type DirectionScope={
  session:InteractiveSessionState;
  pane:CameraPreset;
  plane:CPlaneState;
  revision:number;
  layout:ViewportLayout;
};
const directions=new Set(["Line","Polyline","Curve","InterpCrv","Rectangle","Polygon","Move","Copy"]);
export function rhinoOsnapSuspended(profile:InteractionProfile,altHeld:boolean) {
  return profile==="rhino"&&altHeld;
}

export type RhinoDirectionSample={
  scope:DirectionScope; clientX:number; clientY:number; shift:boolean;
};
const sameDirectionScope=(a:DirectionScope,b:DirectionScope)=>a.session===b.session&&a.pane===b.pane&&
  a.plane===b.plane&&a.revision===b.revision&&a.layout===b.layout;

export function resolveRhinoDirectionSample(sample:RhinoDirectionSample, live:DirectionScope|undefined,
  resolve:(sample:RhinoDirectionSample)=>Pt|undefined) {
  if(!live||!sameDirectionScope(sample.scope,live)||!Number.isFinite(sample.clientX)||!Number.isFinite(sample.clientY))return;
  // The screen position was physically sampled in this exact command step.
  // Re-run the current camera/aids resolver instead of trusting a cached pick.
  return resolve(sample);
}

function currentBase(scope:DirectionScope):Pt|undefined {
  const s=scope.session;
  if(!directions.has(s.commandName)||s.options.__selecting==="Yes"||s.pickConstraint.kind!=="cplane"||
      s.sketchPencil||s.facePlane||s.exactTransformPostSelect)return;
  const base=s.pickedPoints[s.pickedPoints.length-1];
  return base?.every(Number.isFinite)?base:undefined;
}

export function createRhinoDirectionLock(){
  let stored:{scope:DirectionScope;ray:Ray;base:Pt}|undefined;
  const clear=()=>{stored=undefined;};
  const active=(scope:DirectionScope|undefined)=>{
    if(!stored)return;
    const a=stored.scope, base=scope&&currentBase(scope);
    if(!scope||!sameDirectionScope(a,scope)||!base||!base.every((n,i)=>n===stored!.base[i])){
      clear();return;
    }
    const {ray}=stored;
    return { origin:[...stored.base] as Pt, project(p:Pt):Pt|undefined {
      if(!p.every(Number.isFinite))return;
      const projected=ray.closestPointToPoint(new Vector3(...p),new Vector3()).toArray();
      return projected.every(Number.isFinite)?projected:undefined;
    }};
  };
  return {
    clear,active,
    toggle(scope:DirectionScope,point:Pt) {
      if(active(scope)){clear();return true;}
      const base=currentBase(scope);
      if(!base||!point.every(Number.isFinite))return false;
      const delta=new Vector3(...point).sub(new Vector3(...base));
      const length=delta.length();
      if(!Number.isFinite(length)||length<=1e-9)return false;
      stored={scope,ray:new Ray(new Vector3(...base),delta.divideScalar(length)),base:[...base]};
      return true;
    },
  };
}

function canUseElevator(scope:DirectionScope,temporary=false):boolean {
  const s=scope.session;
  return (temporary||scope.pane==="perspective"||scope.pane==="isometric") &&
    s.pickConstraint.kind==="cplane" &&
    s.options.__selecting!=="Yes" &&
    !s.sketchPencil && !s.facePlane && !s.exactTransformPostSelect;
}

export type ViewportElevatorHandle = {
  active(): boolean;
  cancel(): boolean;
  commitDistance(raw: string, units: import("../core/measurement").MeasurementUnit): boolean;
};

export function createRhinoElevatorLock(){
  let stored:{scope:DirectionScope;base:Pt;axis:Pt;temporary:boolean}|undefined;
  const clear=()=>{const had=!!stored;stored=undefined;return had;};
  const makeActive=(base:Pt,axis:Pt)=>({
    base:[...base] as Pt,
    axis:[...axis] as Pt,
    resolve(ray:Ray,gridStep:number,snapPoint?:Pt):Pt|undefined {
      if(snapPoint&&snapPoint.every(Number.isFinite)){
        const t=(snapPoint[0]-base[0])*axis[0]+(snapPoint[1]-base[1])*axis[1]+(snapPoint[2]-base[2])*axis[2];
        return [base[0]+axis[0]*t,base[1]+axis[1]*t,base[2]+axis[2]*t];
      }
      return surfaceDistancePoint(base,axis,ray,gridStep)??undefined;
    },
    pointAtOffset(offset:number):Pt|undefined {
      if(!Number.isFinite(offset))return undefined;
      return [base[0]+axis[0]*offset,base[1]+axis[1]*offset,base[2]+axis[2]*offset];
    },
  });
  const active=(scope:DirectionScope|undefined)=>{
    if(!stored)return;
    if(!scope||!sameDirectionScope(stored.scope,scope)||!canUseElevator(scope,stored.temporary)||!stored.base.every(Number.isFinite)){
      stored=undefined;return;
    }
    return makeActive(stored.base,stored.axis);
  };
  const current=(resolveScope:(pane:CameraPreset)=>DirectionScope|undefined)=>{
    if(!stored)return;
    const live=resolveScope(stored.scope.pane);
    if(!live||!sameDirectionScope(stored.scope,live)||!canUseElevator(live,stored.temporary)||!stored.base.every(Number.isFinite)){
      stored=undefined;return;
    }
    return {scope:live,...makeActive(stored.base,stored.axis)};
  };
  return {
    clear,active,current,
    pane:():CameraPreset|undefined=>stored?.scope.pane,
    begin(scope:DirectionScope|undefined,base:Pt,temporary=false) {
      if(!scope||!canUseElevator(scope,temporary)||!base.every(Number.isFinite))return false;
      stored={scope,base:[...base],axis:cplaneZAxis(scope.plane),temporary};
      return true;
    },
  };
}
