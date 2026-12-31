import type {RhinoUnitSystem,Vec3} from "../types/blueprint";
import {cplaneZAxis,normalizeCPlane,type CPlaneState} from "./cplane";

export type DimensionDirection="auto"|"horizontal"|"vertical"|"aligned";
export type DimensionStyle=Readonly<{unit:RhinoUnitSystem;decimals:number;showUnits:boolean;trailingZeros:boolean;
  textHeightMm:number;markerSizeMm:number;marker:"tick"|"arrow";extensionGapMm:number;extensionOverrunMm:number;textOffsetMm:number;modelScale:number}>;
export const DEFAULT_DIMENSION_STYLE:DimensionStyle=Object.freeze({unit:"mm",decimals:0,showUnits:false,trailingZeros:false,
  textHeightMm:2.5,markerSizeMm:2,marker:"tick",extensionGapMm:1,extensionOverrunMm:1.5,textOffsetMm:1,modelScale:100});
const unitFactor:Record<RhinoUnitSystem,number>={m:1,mm:1000,cm:100,ft:1/.3048,in:1/.0254};
export function sanitizeDimensionStyle(input:unknown):DimensionStyle|undefined {
  if(!input||typeof input!=="object"||Array.isArray(input))return;
  const o=input as Partial<DimensionStyle>,d=DEFAULT_DIMENSION_STYLE;
  const n=(v:unknown,f:number,min:number,max:number)=>typeof v==="number"&&Number.isFinite(v)?Math.max(min,Math.min(max,v)):f;
  return {unit:o.unit&&Object.prototype.hasOwnProperty.call(unitFactor,o.unit)?o.unit:d.unit,
    decimals:Math.round(n(o.decimals,d.decimals,0,8)),showUnits:typeof o.showUnits==="boolean"?o.showUnits:d.showUnits,
    trailingZeros:typeof o.trailingZeros==="boolean"?o.trailingZeros:d.trailingZeros,
    textHeightMm:n(o.textHeightMm,d.textHeightMm,.1,100),markerSizeMm:n(o.markerSizeMm,d.markerSizeMm,.1,100),marker:o.marker==="arrow"?"arrow":"tick",
    extensionGapMm:n(o.extensionGapMm,d.extensionGapMm,0,100),extensionOverrunMm:n(o.extensionOverrunMm,d.extensionOverrunMm,0,100),
    textOffsetMm:n(o.textOffsetMm,d.textOffsetMm,0,100),modelScale:n(o.modelScale,d.modelScale,1,100000)};
}
export function formatDimension(valueMetres:number,style:DimensionStyle,power:1|2|3=1):string {
  const value=valueMetres*unitFactor[style.unit]**power;
  let text=Number.isFinite(value)?value.toFixed(style.decimals):String(value);
  if(!style.trailingZeros&&text.includes("."))text=text.replace(/\.?0+$/,"");
  if(/^\-0(?:\.0+)?$/.test(text))text=text.slice(1);
  return text+(style.showUnits?` ${style.unit}${power===1?"":power===2?"²":"³"}`:"");
}
export type DimensionChainGeometry=Readonly<{points:Vec3[];axis:Vec3;side:Vec3;baseline:Vec3}>;
export type DimensionChainLayout=Readonly<{segments:readonly (readonly [Vec3,Vec3])[];labels:readonly {position:Vec3;text:string;metres:number}[];textHeight:number}>;
const v=(x:number,y:number,z:number):Vec3=>({x:x===0?0:x,y:y===0?0:y,z:z===0?0:z});
const arr=(p:readonly number[])=>v(p[0],p[1],p[2]);
const plus=(a:Vec3,b:Vec3)=>v(a.x+b.x,a.y+b.y,a.z+b.z);
const minus=(a:Vec3,b:Vec3)=>v(a.x-b.x,a.y-b.y,a.z-b.z);
const mul=(a:Vec3,s:number)=>v(a.x*s,a.y*s,a.z*s);
const dot=(a:Vec3,b:Vec3)=>a.x*b.x+a.y*b.y+a.z*b.z;
const cross=(a:Vec3,b:Vec3)=>v(a.y*b.z-a.z*b.y,a.z*b.x-a.x*b.z,a.x*b.y-a.y*b.x);
const length=(a:Vec3)=>Math.hypot(a.x,a.y,a.z);
const norm=(a:Vec3)=>{const l=length(a);return l>1e-9&&Number.isFinite(l)?mul(a,1/l):undefined;};
const finite=(a:Vec3)=>!!a&&[a.x,a.y,a.z].every(Number.isFinite);
export function dimensionDirection(raw:unknown):DimensionDirection {
  const key=String(raw??"").toLowerCase();return key==="horizontal"||key==="vertical"||key==="aligned"?key:"auto";
}
/** The authored model points stay in metres. One signed common baseline and
 * one CPlane-relative axis are derived from actual picked references and the
 * user's independent baseline click. Projection order removes zero intervals. */
export function makeDimensionChain(points:readonly Vec3[],offset:Vec3,plane:CPlaneState,direction:DimensionDirection):DimensionChainGeometry|undefined {
  if(points.length<2||!points.every(finite)||!finite(offset))return;
  const frame=normalizeCPlane(plane),x=arr(frame.xAxis),y=arr(frame.yAxis),normal=arr(cplaneZAxis(frame)),first=points[0];
  let axis=direction==="vertical"?y:x;
  if(direction==="auto"){
    let xmin=0,xmax=0,ymin=0,ymax=0;
    for(const p of points){const d=minus(p,first),u=dot(d,x),w=dot(d,y);xmin=Math.min(xmin,u);xmax=Math.max(xmax,u);ymin=Math.min(ymin,w);ymax=Math.max(ymax,w);}
    axis=xmax-xmin>=ymax-ymin?x:y;
  }else if(direction==="aligned"){
    // First distinct projected direction is the explicit alignment reference.
    const delta=points.slice(1).map(p=>minus(p,first)).find(d=>Math.hypot(dot(d,x),dot(d,y))>1e-9);
    if(!delta)return;
    const aligned=norm(plus(mul(x,dot(delta,x)),mul(y,dot(delta,y))));if(!aligned)return;axis=aligned;
  }
  const perpendicular=norm(cross(normal,axis));if(!perpendicular)return;
  const signed=dot(minus(offset,first),perpendicular);
  const side=signed<0?mul(perpendicular,-1):perpendicular;
  const baseline=plus(first,mul(perpendicular,signed));
  const order=points.map(p=>({p,station:dot(minus(p,first),axis)})).sort((a,b)=>a.station-b.station);
  const unique:typeof order=[];
  for(const item of order)if(!unique.length||Math.abs(item.station-unique[unique.length-1].station)>1e-9)unique.push(item);
  if(unique.length<2)return;
  return {points:unique.map(({p})=>({...p})),axis,side,baseline};
}
export function repositionDimensionChain(chain:DimensionChainGeometry,offset:Vec3):DimensionChainGeometry {
  const signed=dot(minus(offset,chain.points[0]),chain.side);
  return {...chain,side:signed<0?mul(chain.side,-1):chain.side,baseline:plus(chain.points[0],mul(chain.side,signed))};
}
export function isDimensionChainGeometry(value:unknown):value is DimensionChainGeometry {
  const g=value as DimensionChainGeometry|undefined;
  return !!g&&Array.isArray(g.points)&&g.points.length>=2&&g.points.every(finite)&&finite(g.axis)&&finite(g.side)&&finite(g.baseline)&&Math.abs(length(g.axis)-1)<1e-6&&Math.abs(length(g.side)-1)<1e-6&&Math.abs(dot(g.axis,g.side))<1e-6&&g.points.slice(1).every((p,i)=>dot(minus(p,g.points[i]),g.axis)>1e-9);
}
export function dimensionChainLayout(chain:DimensionChainGeometry,style:DimensionStyle,modelPerPaperMm=style.modelScale/1000):DimensionChainLayout {
  const {points,axis,side,baseline}=chain;
  const segments:[Vec3,Vec3][]=[],labels:{position:Vec3;text:string;metres:number}[]=[];
  const textHeight=style.textHeightMm*modelPerPaperMm,mark=style.markerSizeMm*modelPerPaperMm;
  const q=points.map(p=>plus(baseline,mul(axis,dot(minus(p,baseline),axis))));
  const line=(a:Vec3,b:Vec3)=>{if(length(minus(a,b))>1e-12)segments.push([a,b]);};
  q.forEach((at,i)=>{
    const p=points[i],delta=minus(at,p),d=norm(delta)??side;
    line(plus(p,mul(d,Math.min(length(delta),style.extensionGapMm*modelPerPaperMm))),plus(at,mul(d,style.extensionOverrunMm*modelPerPaperMm)));
    if(style.marker==="tick"){
      const diag=norm(plus(axis,side))!;line(plus(at,mul(diag,-mark/2)),plus(at,mul(diag,mark/2)));
    }
  });
  for(let i=1;i<q.length;i++){
    const a=q[i-1],b=q[i],metres=Math.abs(dot(minus(b,a),axis));if(metres<=1e-9)continue;
    line(a,b);
    if(style.marker==="arrow")for(const [tip,dir] of [[a,axis],[b,mul(axis,-1)]] as const){
      const tail=plus(tip,mul(dir,Math.min(mark,metres/3)));line(tip,plus(tail,mul(side,mark*.28)));line(tip,plus(tail,mul(side,-mark*.28)));
    }
    labels.push({position:plus(mul(plus(a,b),.5),mul(side,(style.textOffsetMm+style.textHeightMm*.5)*modelPerPaperMm)),text:formatDimension(metres,style),metres});
  }
  return {segments,labels,textHeight};
}
