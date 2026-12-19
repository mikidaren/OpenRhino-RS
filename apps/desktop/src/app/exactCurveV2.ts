import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import {exactPrimitiveV2Command,type ExactPrimitiveFrameV2} from "./exactPrimitiveV2";

const prompts={
  Polyline:"Points=x,y,z|x,y,z [Closed=true|false]",
  Rectangle:"Width=w Height=h [Origin=x,y,z]",
  Circle:"Radius=r [Center=x,y,z]",
  Arc:"Radius=r Start=degrees End=degrees [Center=x,y,z]",
  NurbsCurve:"Degree=d Knots=k,k,... Controls=x,y,z,w|x,y,z,w|... [Closed=true|false]",
} as const;
export type ExactCurveNameV2=keyof typeof prompts;
export function isExactCurveV2(name:string):name is ExactCurveNameV2 {
  return Object.prototype.hasOwnProperty.call(prompts,name);
}
export const exactCurveV2Prompt=(name:ExactCurveNameV2)=>prompts[name];
type Point=ExactPrimitiveFrameV2["origin"];
type Placed={id:string;placement:ExactPrimitiveFrameV2};
type Control=[number,number,number,number];
export type ExactCurveCommandV2 =
  | {type:"polyline";id:string;points:Point[];closed:boolean}
  | ({type:"rectangle";width:number;height:number}&Placed)
  | ({type:"circle";radius:number}&Placed)
  | ({type:"arc";radius:number;angles:{min:number;max:number}}&Placed)
  | {type:"nurbs_curve";id:string;degree:number;knots:number[];controls:Control[];closed:boolean};

const fields={
  Polyline:["points","closed"], Rectangle:["width","height","origin"], Circle:["radius","center"],
  Arc:["radius","start","end","center"], NurbsCurve:["degree","knots","controls","closed"],
} as const;
const TOL=1e-9;
const MAX_CONTROLS=65_536;
const scalar=(s:string|undefined)=>{
  if(!s||!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(s.trim()))return;
  const n=Number(s);return Number.isFinite(n)?n:undefined;
};
const span=(a:Point,b:Point)=>Math.hypot(a.x-b.x,a.y-b.y,a.z-b.z);
const noncollapsed=(d:number)=>Number.isFinite(d)&&d>TOL;

function named(raw:string,allowed:readonly string[]) {
  const pattern=/(?:^|\s+)([a-z][a-z0-9]*)\s*=\s*/gi;
  const keys=[...raw.matchAll(pattern)];
  if(!keys.length||keys[0].index!==0)return;
  const map=new Map<string,string>();
  for(let i=0;i<keys.length;i++){
    const key=keys[i][1].toLowerCase();
    const value=raw.slice(keys[i].index+keys[i][0].length,keys[i+1]?.index).trim();
    if(!value||!allowed.includes(key)||map.has(key))return;
    map.set(key,value);
  }
  return map;
}

/** Positions are world-space, bare lengths use document units, angles use
 * signed degrees in the current CPlane and knot parameters/weights are unitless.
 * The frontend emits a command only; geometric certification remains in Rust. */
export function prepareExactCurveV2(
  name:string,raw:string,units:MeasurementUnit,id:string,frame:ExactPrimitiveFrameV2,
):ExactCurveCommandV2|undefined {
  if(!isExactCurveV2(name)||!id.trim()||new TextEncoder().encode(id).length>256||/\p{Cc}/u.test(id)||
     raw.length>2*1024*1024)return;
  const input=named(raw.trim(),fields[name]);if(!input)return;
  const length=(key:string)=>parseModelLength(input.get(key)??"",units);
  const point=(raw:string|undefined)=>{
    const parts=raw?.split(",");if(parts?.length!==3)return;
    const [x,y,z]=parts.map(p=>parseModelLength(p,units));
    if(x!==null&&y!==null&&z!==null)return {x,y,z};
  };
  const closedInput=input.get("closed")?.toLowerCase();
  if(closedInput!==undefined&&closedInput!=="true"&&closedInput!=="false")return;
  const closed=closedInput==="true";
  if(name==="Polyline"){
    const list=input.get("points")?.split("|");
    if(!list||list.length<2||list.length>MAX_CONTROLS)return;
    const points=list.map(point);if(points.some(p=>!p))return;
    const all=points as Point[];
    const repeated=span(all[0],all[all.length-1])===0;
    const effective=all.length-(closed&&repeated?1:0);
    if(effective<(closed?3:2)||effective+Number(closed)>MAX_CONTROLS||(!closed&&repeated)||
       all.slice(1).some((p,i)=>!noncollapsed(span(p,all[i])))||
       (closed&&!repeated&&!noncollapsed(span(all[0],all[all.length-1]))))return;
    return {type:"polyline",id,points:all,closed};
  }
  if(name==="NurbsCurve"){
    const degree=scalar(input.get("degree"));
    const rows=input.get("controls")?.split("|"), knotTokens=input.get("knots")?.split(",");
    if(degree===undefined||!Number.isInteger(degree)||degree<1||degree>32||!rows||
      rows.length<=degree||rows.length>MAX_CONTROLS||knotTokens?.length!==rows.length+degree+1)return;
    const rawKnots=knotTokens.map(scalar);if(rawKnots.some(k=>k===undefined))return;
    const knots=rawKnots as number[],u=knots[degree],v=knots[rows.length];
    if(!(v>u)||!Number.isFinite(v-u)||!Number.isFinite(knots[knots.length-1]-knots[0])||
       knots.some((k,i)=>(i>0&&k<knots[i-1])||(u<k&&k<v&&k===knots[i+degree])))return;
    const controls:Control[]=[];
    for(const row of rows){
      const parts=row.split(",");if(parts.length!==4)return;
      const p=point(parts.slice(0,3).join(",")),w=scalar(parts[3]);
      if(!p||w===undefined||w<=0||[p.x,p.y,p.z].some(x=>!Number.isFinite(x*w)||(x!==0&&x*w===0)))return;
      controls.push([p.x,p.y,p.z,w]);
    }
    return {type:"nurbs_curve",id,degree,knots,controls,closed};
  }
  const location=name==="Rectangle"?"origin":"center";
  const origin=input.has(location)?point(input.get(location)):frame.origin;
  if(!origin)return;
  // Reuse the primitive converter's right-handed RigidPlacement checks.
  const basis=exactPrimitiveV2Command({kind:"Sphere",radius:1},id,{...frame,origin});
  if(!basis)return;
  const placement=basis.placement;
  if(name==="Rectangle"){
    const width=length("width"),height=length("height");
    return width!==null&&height!==null&&noncollapsed(width)&&noncollapsed(height)?
      {type:"rectangle",id,placement,width,height}:undefined;
  }
  const radius=length("radius");
  if(radius===null||!noncollapsed(radius))return;
  if(name==="Circle")return {type:"circle",id,placement,radius};
  const start=scalar(input.get("start")),end=scalar(input.get("end"));
  if(start===undefined||end===undefined||!(end-start>0&&end-start<360))return;
  const min=(start/180)*Math.PI,max=(end/180)*Math.PI;
  return Number.isFinite(min)&&Number.isFinite(max)&&max>min&&max-min<2*Math.PI?
    {type:"arc",id,placement,radius,angles:{min,max}}:undefined;
}
