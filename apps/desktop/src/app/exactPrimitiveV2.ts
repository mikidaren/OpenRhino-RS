import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import {canonicalMillimetrePoint,validMillimetreBox} from "../core/architecturalMillimetres";

type Vector=Readonly<{x:number;y:number;z:number}>;
export type ExactPrimitiveFrameV2=Readonly<{origin:Vector;x_axis:Vector;y_axis:Vector;normal:Vector}>;
export type ExactPrimitiveNameV2="Box"|"Cylinder"|"Sphere"|"Cone";
type BoxSize=Readonly<{width:number;depth:number;height:number}>;
type RoundSize=Readonly<{radius:number;height:number}>;
type PlacedPrimitiveIntent=
  | Readonly<{kind:"Box";anchor:"center"|"bottomCenter"} & BoxSize>
  | Readonly<{kind:"Cylinder"|"Cone"} & RoundSize>
  | Readonly<{kind:"Sphere";radius:number}>;
export type ExactPrimitiveIntentV2=PlacedPrimitiveIntent
  | Readonly<{kind:"BoxMillimetres";size_mm:[number,number,number]}>;

type Placed=Readonly<{id:string;placement:ExactPrimitiveFrameV2}>;
type PlacedPrimitiveCommand=
  | Readonly<{type:"box"} & BoxSize & Placed>
  | Readonly<{type:"cylinder"|"cone"} & RoundSize & Placed>
  | Readonly<{type:"sphere";radius:number} & Placed>;
export type ExactPrimitiveCommandV2=PlacedPrimitiveCommand
  | Readonly<{type:"box_mm";id:string;origin_mm:[number,number,number];size_mm:[number,number,number]}>;
type ExactPrimitiveInputV2=
  | Readonly<{kind:"pick";name:ExactPrimitiveNameV2}>
  | Readonly<{kind:"ready";intent:PlacedPrimitiveIntent}>
  | Readonly<{kind:"unsupported"}>;

const unsupported={kind:"unsupported"} as const;
const keys={Box:["width","depth","height"],Cylinder:["radius","height"],Sphere:["radius"],Cone:["radius","height"]} as const;
const positive=(n:number)=>Number.isFinite(n)&&n>0;

export function isExactPrimitiveV2(name:string):name is ExactPrimitiveNameV2 {
  return Object.prototype.hasOwnProperty.call(keys,name);
}

/** This seam receives the argument tail after command/alias resolution.
 * Bare names are point-pick intents and never receive guessed dimensions. */
export function parseExactPrimitiveV2(name:string,raw:string,units:MeasurementUnit):ExactPrimitiveInputV2 {
  if(!isExactPrimitiveV2(name))return unsupported;
  let tail=raw.trim();
  if(!tail)return {kind:"pick",name};
  const required:readonly string[]=keys[name];
  const values=new Map<string,number>();
  while(tail){
    const matched=/^([a-z]+)\s*=\s*(\S+)(?:\s+|$)/i.exec(tail);
    if(!matched)return unsupported;
    const key=matched[1].toLowerCase(),value=parseModelLength(matched[2],units);
    if(!required.includes(key)||values.has(key)||value===null||!positive(value))return unsupported;
    values.set(key,value);
    tail=tail.slice(matched[0].length);
  }
  if(values.size!==required.length)return unsupported;
  if(name==="Box")return {kind:"ready",intent:{kind:name,anchor:"center",
    width:values.get("width")!,depth:values.get("depth")!,height:values.get("height")!}};
  if(name==="Sphere")return {kind:"ready",intent:{kind:name,radius:values.get("radius")!}};
  return {kind:"ready",intent:{kind:name,radius:values.get("radius")!,height:values.get("height")!}};
}

const finite=({x,y,z}:Vector)=>[x,y,z].every(Number.isFinite);
const dot=(a:Vector,b:Vector)=>a.x*b.x+a.y*b.y+a.z*b.z;
function validFrame({origin,x_axis:x,y_axis:y,normal:n}:ExactPrimitiveFrameV2) {
  const eps=128*Number.EPSILON; // Match the Rust RigidPlacement basis bound.
  return finite(origin)&&[x,y,n].every(v=>finite(v)&&Math.abs(dot(v,v)-1)<=eps)&&
    Math.abs(dot(x,y))<=eps&&
    Math.hypot(x.y*y.z-x.z*y.y-n.x,x.z*y.x-x.x*y.z-n.y,x.x*y.y-x.y*y.x-n.z)<=eps;
}

/** Convert an authored placement to the v2 wire convention. No geometry
 * is constructed here: the returned command is executed by KernelSessionV2. */
export function exactPrimitiveV2Command(
  intent:PlacedPrimitiveIntent,id:string,frame:ExactPrimitiveFrameV2,
):PlacedPrimitiveCommand|null;
export function exactPrimitiveV2Command(
  intent:ExactPrimitiveIntentV2,id:string,frame:ExactPrimitiveFrameV2,
):ExactPrimitiveCommandV2|null;
export function exactPrimitiveV2Command(
  intent:ExactPrimitiveIntentV2,id:string,frame:ExactPrimitiveFrameV2,
):ExactPrimitiveCommandV2|null {
  if(!id.trim()||/[\u0000-\u001f\u007f-\u009f]/.test(id)||!validFrame(frame))return null;
  const {origin:o,x_axis:x,y_axis:y,normal:n}=frame;
  const at=(origin:Vector):Placed=>({id,placement:{origin:{...origin},x_axis:{...x},y_axis:{...y},normal:{...n}}});
  if(intent.kind==="BoxMillimetres"){
    const origin_mm=canonicalMillimetrePoint([o.x,o.y,o.z]);
    const {size_mm}=intent;
    return origin_mm && validMillimetreBox(origin_mm,size_mm) &&
      x.x===1 && x.y===0 && x.z===0 && y.x===0 && y.y===1 && y.z===0 && n.x===0 && n.y===0 && n.z===1
      ? {type:"box_mm",id,origin_mm,size_mm:[...size_mm]} : null;
  }
  if(intent.kind==="Box"){
    const {width,depth,height,anchor}=intent;
    if(![width,depth,height].every(positive))return null;
    // V2 Box is [0,width] × [0,depth] × [0,height], not center-based.
    const halfHeight=anchor==="center"?height/2:0;
    const origin={
      x:o.x-x.x*width/2-y.x*depth/2-n.x*halfHeight,
      y:o.y-x.y*width/2-y.y*depth/2-n.y*halfHeight,
      z:o.z-x.z*width/2-y.z*depth/2-n.z*halfHeight,
    };
    return finite(origin)?{type:"box",...at(origin),width,depth,height}:null;
  }
  if(!positive(intent.radius))return null;
  if(intent.kind==="Sphere")return {type:"sphere",...at(o),radius:intent.radius};
  if(!positive(intent.height))return null;
  return {type:intent.kind==="Cylinder"?"cylinder":"cone",...at(o),radius:intent.radius,height:intent.height};
}
