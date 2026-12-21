import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {Vec3} from "../types/blueprint";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import {
  exactEditV2Command,
  type ExactEditAuthorityV2,type ExactEditIntentV2,type ExactEditResolutionV2,type ExactEditSelectionV2,
} from "./exactEditV2";

type XYZ = Readonly<Vec3>;
type Axis = "x"|"y"|"z";
type TypedEditFrame = Readonly<{
  documentId:string; revision:number; bodyId:string; placement:KernelDisplayPlacementV2;
}>;
type TypedEditOptions = Readonly<{frame?:TypedEditFrame;newBodyId?:string}>;
type TypedEditResult = ExactEditResolutionV2 | {kind:"unhandled"} | {
  kind:"rejected";reason:"explicitParametersRequired"|"invalidTypedInput"|"missingBodyFrame"|
    "unsupportedWorldTransform"|"translatedCopyUnsupported";
};
const aliases = {
  scale1d:"scale1d",scale2d:"scale2d",scale:"scale",scalenu:"scale3d",scale3d:"scale3d",
  mirror:"mirror",copy:"copy",rotate:"rotate",rotate3d:"rotate",
} as const;
const axes = ["x","y","z"] as const;
const safeUnits:readonly MeasurementUnit[] = ["m","mm","cm","ft","in"];
const finite = (p:XYZ) => axes.every(axis=>Number.isFinite(p[axis]));
const eps = 128*Number.EPSILON; // Rust RigidPlacement basis bound.
const dot = (a:XYZ,b:XYZ) => a.x*b.x+a.y*b.y+a.z*b.z;
const length = (p:XYZ) => Math.hypot(p.x,p.y,p.z);
const vec = (x:number,y:number,z:number):Vec3 => ({x:x||0,y:y||0,z:z||0});

function rigid(frame:KernelDisplayPlacementV2) {
  const {origin,x_axis:x,y_axis:y,normal:z}=frame;
  return finite(origin) && [x,y,z].every(axis=>finite(axis)&&Math.abs(dot(axis,axis)-1)<=eps) &&
    Math.abs(dot(x,y))<=eps && Math.hypot(
      x.y*y.z-x.z*y.y-z.x,x.z*y.x-x.x*y.z-z.y,x.x*y.y-x.y*y.x-z.z,
    )<=eps;
}
export function numeric(input:string):number|null {
  if(!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(input))return null;
  const n=Number(input);
  return Number.isFinite(n)?n:null;
}
export function triple(input:string,parse:(value:string)=>number|null):Vec3|null {
  const parts=input.split(",");
  if(parts.length!==3)return null;
  const [x,y,z]=parts.map(p=>parse(p.trim()));
  return x!=null&&y!=null&&z!=null?vec(x,y,z):null;
}
export function explicitOptions(raw:string) {
  const input=raw.trim();
  const matches=[...input.matchAll(/(?:^|\s)([a-z][a-z0-9]*)\s*=\s*/gi)];
  if(!matches.length||matches[0]!.index!==0)return null;
  const options=new Map<string,string>();
  for(let i=0;i<matches.length;i++){
    const match=matches[i]!,key=match[1]!.toLowerCase();
    const value=input.slice(match.index!+match[0].length,matches[i+1]?.index).trim();
    if(!value||options.has(key))return null;
    options.set(key,value);
  }
  return options;
}
function localAxis(direction:XYZ,basis:readonly XYZ[]):Axis|undefined {
  const n=length(direction);
  if(!Number.isFinite(n)||n===0)return;
  const unit={x:direction.x/n,y:direction.y/n,z:direction.z/n};
  const components=basis.map(axis=>Math.abs(dot(unit,axis)));
  return axes.find((_,i)=>Math.abs(components[i]!-1)<=eps &&
    components.every((value,j)=>j===i||value<=eps));
}
/** R^T diag(world factors) R is safe only when each local direction is
 * an eigenvector of world scale. Reuse the authored factors, not an approximation. */
function scaleInLocalAxes(factors:XYZ,basis:readonly XYZ[]):Vec3|null {
  const local=basis.map(axis=>{
    const active=axes.filter(component=>Math.abs(axis[component])>eps);
    const first=active[0];
    return first&&active.every(component=>factors[component]===factors[first])?factors[first]:null;
  });
  if(local[0]==null||local[1]==null||local[2]==null)return null;
  return vec(local[0],local[1],local[2]);
}

/** Names are already canonicalized by Rhino command resolution. A recognized
 * refusal must not route to legacy mesh geometry. Never infer a placement from
 * a cache bound to another revision, viewport, entity, or selection. */
export function exactTypedEditV2(
  commandName:string, raw:string, units:MeasurementUnit, selection:ExactEditSelectionV2,
  authority:ExactEditAuthorityV2, options:TypedEditOptions={},
):TypedEditResult {
  const name=commandName.trim().toLowerCase();
  if(!Object.prototype.hasOwnProperty.call(aliases,name))return {kind:"unhandled"};
  const command=aliases[name as keyof typeof aliases];
  const reject=(reason:Extract<TypedEditResult,{kind:"rejected"}>["reason"]):TypedEditResult=>({kind:"rejected",reason});
  if(!raw.trim())return reject("explicitParametersRequired");
  if(!safeUnits.includes(units))return reject("invalidTypedInput");
  if(selection.documentId!==authority.documentId||selection.revision!==authority.revision)return reject("staleSelection");
  const [target]=selection.targets;
  if(selection.targets.length!==1||!target)return reject("singleTargetRequired");
  if(target.kind!=="body")return reject("bodyRequired");
  if(authority.entities.get(target.bodyId)?.kind!=="body")return reject("unknownBody");

  const args=explicitOptions(raw);
  if(!args)return reject("invalidTypedInput");
  const required:Record<typeof command,readonly string[]>={
    scale1d:["factor","center","axis"],scale2d:["factor","center"],scale:["factor","center"],
    scale3d:["factors","center"],mirror:["point","normal"],copy:["delta"],rotate:["angle","center","axis"],
  };
  const keys=required[command];
  const copy=args.get("copy")?.toLowerCase();
  if((copy!==undefined&&(command==="copy"||copy!=="no"))||
      !keys.every(key=>args.has(key))||[...args.keys()].some(key=>key!=="copy"&&!keys.includes(key)))
    return reject("invalidTypedInput");

  const input=(key:string)=>args.get(key)!; // required keys checked above
  const point=(key:string)=>triple(input(key),v=>parseModelLength(v,units));
  const direction=(key:string)=>triple(input(key),numeric);
  const ready=(intent:ExactEditIntentV2)=>exactEditV2Command(intent,selection,authority);

  if(command==="copy"){
    const delta=point("delta");
    if(!delta||!options.newBodyId)return reject("invalidTypedInput");
    if(delta.x!==0||delta.y!==0||delta.z!==0)return reject("translatedCopyUnsupported");
    return ready({kind:"copy",newBodyId:options.newBodyId});
  }
  const pivot=point(command==="mirror"?"point":"center");
  if(!pivot)return reject("invalidTypedInput");
  if(command==="rotate"){
    const degrees=numeric(input("angle")), worldAxis=direction("axis");
    if(degrees===null||Math.abs(degrees)>360||!worldAxis||!Number.isFinite(length(worldAxis))||length(worldAxis)===0)
      return reject("invalidTypedInput");
    return ready({kind:"rotate",worldPivot:pivot,worldAxis,radians:(degrees/180)*Math.PI});
  }
  const frame=options.frame;
  if(!frame||frame.documentId!==authority.documentId||frame.revision!==authority.revision||
      frame.bodyId!==target.bodyId||!rigid(frame.placement))return reject("missingBodyFrame");
  const {origin,x_axis,y_axis,normal}=frame.placement;
  const basis=[x_axis,y_axis,normal] as const;
  const dp={x:pivot.x-origin.x,y:pivot.y-origin.y,z:pivot.z-origin.z};
  const localPivot={x:dot(dp,x_axis),y:dot(dp,y_axis),z:dot(dp,normal)};
  if(!finite(localPivot))return reject("invalidTypedInput");
  if(command==="mirror"){
    const plane=direction("normal");
    const axis=plane&&localAxis(plane,basis);
    return axis?ready({kind:"mirror",localAxis:axis,localPlaneCoordinate:localPivot[axis]})
      :reject("unsupportedWorldTransform");
  }
  if(command==="scale3d"){
    const factors=direction("factors");
    if(!factors||axes.some(axis=>factors[axis]<=0))return reject("invalidTypedInput");
    const local=scaleInLocalAxes(factors,basis);
    return local?ready({kind:"scale3d",localPivot,factors:local}):reject("unsupportedWorldTransform");
  }
  const factor=numeric(input("factor"));
  if(factor===null||factor<=0)return reject("invalidTypedInput");
  if(command==="scale")return ready({kind:"scale3d",localPivot,factors:vec(factor,factor,factor)});
  if(command==="scale1d"){
    const worldAxis=direction("axis");
    const axis=worldAxis&&localAxis(worldAxis,basis);
    return axis?ready({kind:"scale1d",localPivot,axis,factor}):reject("unsupportedWorldTransform");
  }
  const skip=localAxis({x:0,y:0,z:1},basis);
  if(!skip)return reject("unsupportedWorldTransform");
  const inPlane=axes.filter(axis=>axis!==skip);
  return ready({kind:"scale2d",localPivot,axes:[inPlane[0]!,inPlane[1]!],factors:[factor,factor]});
}
