import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {Vec3} from "../types/blueprint";
import type {ExactEditAuthorityV2, ExactEditSelectionV2} from "./exactEditV2";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";

export type ExactSplitFrameV2 = Readonly<{
  documentId:string; revision:number; bodyId:string; placement:KernelDisplayPlacementV2;
}>;
export type ExactSplitCommandV2 = {
  type:"split_plane"; body:string;
  local_plane:{origin:Vec3; x_axis:Vec3; y_axis:Vec3; normal:Vec3};
  negative_body:string; positive_body:string; section_face:string;
};
type Rejection = "staleSelection"|"bodyRequired"|"unknownBody"|"missingBodyFrame"|"invalidParameters"|"invalidOutputIds";
export type ExactSplitResolutionV2 =
  | {kind:"ready"; documentId:string; expectedRevision:number; command:ExactSplitCommandV2}
  | {kind:"rejected";reason:Rejection};

type XYZ = Readonly<Vec3>;
const vec = (x:number,y:number,z:number):Vec3 => ({
  x:x===0?0:x,y:y===0?0:y,z:z===0?0:z,
});
const finite = ({x,y,z}:XYZ)=>Number.isFinite(x)&&Number.isFinite(y)&&Number.isFinite(z);
const dot = (a:XYZ,b:XYZ)=>a.x*b.x+a.y*b.y+a.z*b.z;
const cross = (a:XYZ,b:XYZ)=>vec(a.y*b.z-a.z*b.y,a.z*b.x-a.x*b.z,a.x*b.y-a.y*b.x);
const delta = (a:XYZ,b:XYZ)=>vec(a.x-b.x,a.y-b.y,a.z-b.z);
const length = (p:XYZ)=>Math.hypot(p.x,p.y,p.z);
// Matches Rust RigidPlacement basis bound; never repair an invalid read frame.
const placementEps=128*Number.EPSILON;

function rigid({origin,x_axis:x,y_axis:y,normal:z}:KernelDisplayPlacementV2):boolean {
  return finite(origin)&&[x,y,z].every(p=>finite(p)&&Math.abs(dot(p,p)-1)<=placementEps)&&
    Math.abs(dot(x,y))<=placementEps&&length(delta(cross(x,y),z))<=placementEps;
}

function unit(p:XYZ):Vec3|undefined {
  const scale=Math.max(Math.abs(p.x),Math.abs(p.y),Math.abs(p.z));
  if(!Number.isFinite(scale)||scale===0)return;
  // Dividing first avoids overflow and subnormal underflow from a raw norm.
  const scaled=vec(p.x/scale,p.y/scale,p.z/scale),n=length(scaled);
  return vec(scaled.x/n,scaled.y/n,scaled.z/n);
}

function tuple(input:string,parse:(value:string)=>number|null):Vec3|undefined {
  const parts=input.split(",");
  if(parts.length!==3)return;
  const [x,y,z]=parts.map(p=>parse(p.trim()));
  if(x!=null&&y!=null&&z!=null)return vec(x,y,z);
}

function numberToken(text:string):number|null {
  if(!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(text))return null;
  const value=Number(text);
  return Number.isFinite(value)?value:null;
}

const validId=(id:string)=>typeof id==="string"&&id.trim().length>0&&!/[\x00-\x1f\x7f-\x9f]/.test(id);
const reject=(reason:Rejection):ExactSplitResolutionV2=>({kind:"rejected",reason});

/** Prepare exactly one CAS SplitPlane for the caller's already-minted exact body
 * selection. Coordinates refer to world axes; explicit length units override
 * the document unit. Only the Rust session decides geometry support and IDs. */
export function prepareExactSplitV2(
  raw:string, units:MeasurementUnit, selection:ExactEditSelectionV2, authority:ExactEditAuthorityV2,
  frame:ExactSplitFrameV2|undefined, mintId:()=>string,
):ExactSplitResolutionV2 {
  const {documentId,revision,entities}=authority;
  if(!validId(documentId)||!Number.isSafeInteger(revision)||revision<0||
      selection.documentId!==documentId||selection.revision!==revision)return reject("staleSelection");
  const [target]=selection.targets;
  if(selection.targets.length!==1||target?.kind!=="body")return reject("bodyRequired");
  const body=target.bodyId,stored=entities.get(body);
  if(!validId(body)||stored?.kind!=="body")return reject("unknownBody");
  if(!frame||frame.documentId!==documentId||frame.revision!==revision||
      frame.bodyId!==body||!rigid(frame.placement))return reject("missingBodyFrame");
  if(raw.length>512||!(["m","mm","cm","ft","in"] as const).includes(units))return reject("invalidParameters");
  const input=raw.trim(),args=/^(Point|Normal)\s*=\s*(.*?)\s+(Point|Normal)\s*=\s*(.+)$/i.exec(input);
  if(!args||args[1]!.toLowerCase()===args[3]!.toLowerCase())return reject("invalidParameters");
  const firstIsPoint=args[1]!.toLowerCase()==="point";
  const worldPoint=tuple(args[firstIsPoint?2:4]!,v=>parseModelLength(v,units));
  const direction=tuple(args[firstIsPoint?4:2]!,numberToken);
  const worldNormal=direction&&unit(direction);
  if(!worldPoint||!worldNormal)return reject("invalidParameters");

  const {origin:bodyOrigin,x_axis:xAxis,y_axis:yAxis,normal:zAxis}=frame.placement;
  const toLocal=(p:XYZ)=>vec(dot(p,xAxis),dot(p,yAxis),dot(p,zAxis));
  const origin=toLocal(delta(worldPoint,bodyOrigin)),normal=unit(toLocal(worldNormal));
  if(!finite(origin)||!normal)return reject("invalidParameters");
  const hint=Math.abs(normal.z)<0.9?vec(0,0,1):vec(0,1,0);
  const x_axis=unit(cross(hint,normal));
  const y_axis=x_axis&&unit(cross(normal,x_axis));
  if(!x_axis||!y_axis)return reject("invalidParameters");
  const negative_body=mintId(),positive_body=mintId(),section_face=mintId();
  const ids=[negative_body,positive_body,section_face];
  if(ids.some(id=>!validId(id)||entities.has(id))||new Set(ids).size!==ids.length||
      stored.faceIds.has(section_face))return reject("invalidOutputIds");
  return {kind:"ready",documentId,expectedRevision:revision,command:{
    type:"split_plane",body,local_plane:{origin,x_axis,y_axis,normal},negative_body,positive_body,section_face,
  }};
}
