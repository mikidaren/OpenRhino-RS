// Construct only a provisional outline in TS. The selected points become one
// exact signed plane frame + analytic rectangle for Rust PlanarSrf authoring.
import {formatMeasurement,parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {InteractivePreview,PickConstraint} from "../types/blueprint";
import type {CPlaneState} from "../viewport/cplane";

type Pt=[number,number,number];
type Context={id:string;plane:CPlaneState;units:MeasurementUnit};
type Input={kind:"point";point:Pt}|{kind:"text";text:string;cursor?:Pt}|{kind:"finish"};
type Draft={
  prompt:string;points:Pt[];options?:Record<string,string>;pickConstraint?:PickConstraint;
  step(input:Input):Draft|{command:Readonly<Record<string,unknown>>}|{error:string};
  preview(point:Pt):InteractivePreview|null;
};
const eps=1e-9;
const add=(a:Pt,b:Pt):Pt=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const sub=(a:Pt,b:Pt):Pt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const mul=(a:Pt,k:number):Pt=>[a[0]*k,a[1]*k,a[2]*k];
const dot=(a:Pt,b:Pt)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const cross=(a:Pt,b:Pt):Pt=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const norm=(a:Pt)=>Math.hypot(...a);
const unsignedZero=(a:Pt):Pt=>a.map(n=>n===0?0:n) as Pt;
const finite=(a:Pt)=>a.length===3&&a.every(Number.isFinite);
function length(a:Pt){const n=norm(a);return Number.isFinite(n)&&n>eps?n:undefined;}
function unit(a:Pt){const n=length(a);return n===undefined?undefined:mul(a,1/n);}
function coordinate(text:string,ctx:Context,previous:Pt):Pt|undefined {
  const prefix=/^([wr])\s*/i.exec(text)?.[1].toLowerCase();
  const pieces=text.slice(prefix?.length??0).split(",");
  if(pieces.length!==3)return;
  const values=pieces.map(p=>parseModelLength(p.trim(),ctx.units));
  if(values.some(n=>n===null||!Number.isFinite(n)))return;
  const [x,y,z]=values as Pt;
  if(prefix==="w")return [x,y,z];
  const {origin,xAxis,yAxis}=ctx.plane;
  const normal=cross(xAxis,yAxis);
  return add(prefix==="r"?previous:origin,add(mul(xAxis,x),add(mul(yAxis,y),mul(normal,z))));
}

function start(raw:string,ctx:Context,vertical:boolean):Draft|undefined {
  if(raw.trim()||!ctx.id||!finite(ctx.plane.origin)||!finite(ctx.plane.xAxis)||!finite(ctx.plane.yAxis))return;
  const up=unit(cross(ctx.plane.xAxis,ctx.plane.yAxis));
  if(!up)return;
  // Two base points define the first edge. 3Point removes the component
  // parallel to that edge; Vertical constrains height to the CPlane normal.
  function widthAt(origin:Pt,axis:Pt,p:Pt){
    const d=sub(p,origin);
    return vertical?mul(up!,dot(d,up!)):sub(d,mul(axis,dot(d,axis)));
  }
  const drafts=(points:Pt[]):Draft=>{
    const [a,b]=points;
    const axis=a&&b?unit(sub(b,a)):undefined;
    const prompt=!a?"Start of plane edge:":!b?"End of plane edge:":vertical?"Height of vertical plane:":"Opposite side of plane:";
    const mode=vertical?"Vertical":"3Point";
    function preview(p:Pt):InteractivePreview|null {
      if(!a||!finite(p))return null;
      if(!b)return length(sub(p,a))?{curves:[],meshes:[],markers:[],guideLines:[{from:a,to:p}]}:null;
      if(!axis)return null;
      const offset=widthAt(a,axis,p),height=length(offset);
      if(height===undefined)return null;
      const c=add(b,offset),d=add(a,offset);
      return {curves:[],meshes:[],markers:[],guideLines:[{from:a,to:b},{from:b,to:c},{from:c,to:d},{from:d,to:a}],
        dimensionLabel:formatMeasurement(height,1,ctx.units),dimensionAnchor:d};
    }
    return {prompt,points,options:{Mode:mode},
      pickConstraint:vertical&&a&&b?{kind:"surface-distance",basePoint:a,axis:up!}:{kind:"cplane"},
      preview,
      step(input){
        if(input.kind==="finish")return {error:prompt};
        let p=input.kind==="point"?input.point:coordinate(input.text.trim(),ctx,b??a??ctx.plane.origin);
        if(input.kind==="text"&&!p&&a){
          const n=parseModelLength(input.text.trim(),ctx.units);
          if(n!==null&&Number.isFinite(n)&&Math.abs(n)>eps){
            if(!b && input.cursor){
              const direction=unit(sub(input.cursor,a));
              if(direction)p=add(a,mul(direction,n));
            }else if(b&&axis){
              const direction=vertical?up:input.cursor?unit(widthAt(a,axis,input.cursor)):undefined;
              if(direction)p=add(a,mul(direction,n));
            }
          }
        }
        if(!p||!finite(p))return {error:prompt};
        if(!a)return drafts([[...p]]);
        if(!b){
          const v=sub(p,a),n=length(v);
          if(!n||vertical&&Math.abs(dot(v,up!))>eps*Math.max(1,n))
            return {error:vertical?"Pick a nonzero edge parallel to the construction plane.":"Pick a distinct second point."};
          return drafts([a,[...p]]);
        }
        if(!axis)return {error:"Pick a valid base edge."};
        const offset=widthAt(a,axis,p),height=length(offset),width=length(sub(b,a)),y=unit(offset);
        if(!width||!height||!y)return {error:"Choose a nonzero height away from the base edge."};
        const corners:[[number,number],[number,number],[number,number],[number,number]]=[[0,0],[width,0],[width,height],[0,height]];
        const profile={bodyId:ctx.id,frame:{origin:unsignedZero(a),xAxis:unsignedZero(axis),yAxis:unsignedZero(y),normal:unsignedZero(cross(axis,y))},
          outer:corners.map((start,i)=>({type:"line",start,end:corners[(i+1)%4]})),holes:[]};
        return {command:{type:"planar_srf_profile",profile}};
      },
    };
  };
  return drafts([]);
}

export const startPlane3PointV2=(raw:string,context:Context)=>start(raw,context,false);
export const startPlaneVerticalV2=(raw:string,context:Context)=>start(raw,context,true);

// Two opposite corners in the CPlane's orthonormal UV frame. The picked pair
// only spans the rectangle; the frame stays right-handed (xHat, yHat, up).
export function startPlaneV2(raw:string,ctx:Context):Draft|undefined {
  if(raw.trim()||!ctx.id||!finite(ctx.plane.origin)||!finite(ctx.plane.xAxis)||!finite(ctx.plane.yAxis))return;
  const xHat=unit(ctx.plane.xAxis);
  const up=unit(cross(ctx.plane.xAxis,ctx.plane.yAxis));
  const yHat=up&&xHat?unit(cross(up,xHat)):undefined;
  if(!xHat||!up||!yHat)return;
  function planeCoordinate(text:string,a:Pt):Pt|undefined {
    const trimmed=text.trim();
    const p=coordinate(trimmed,ctx,a);
    if(p)return p;
    const pieces=trimmed.split(",");
    if(pieces.length!==2)return;
    const values=pieces.map(p=>parseModelLength(p.trim(),ctx.units));
    if(values.some(n=>n===null||!Number.isFinite(n)))return;
    const [dx,dy]=values as [number,number];
    return add(a,add(mul(xHat!,dx),mul(yHat!,dy)));
  }
  const drafts=(points:Pt[]):Draft=>{
    const [a]=points;
    const prompt=!a?"First corner of plane:":"Other corner of plane:";
    function preview(p:Pt):InteractivePreview|null {
      if(!a||!finite(p))return null;
      const d=sub(p,a),dx=dot(d,xHat!),dy=dot(d,yHat!);
      if(Math.abs(dx)<=eps||Math.abs(dy)<=eps)return null;
      const w=Math.abs(dx),h=Math.abs(dy);
      const origin=add(a,add(mul(xHat!,Math.min(0,dx)),mul(yHat!,Math.min(0,dy))));
      const c0=origin,c1=add(origin,mul(xHat!,w)),c2=add(c1,mul(yHat!,h)),c3=add(origin,mul(yHat!,h));
      return {curves:[],meshes:[],markers:[],
        guideLines:[{from:c0,to:c1},{from:c1,to:c2},{from:c2,to:c3},{from:c3,to:c0}],
        dimensionLabel:`${formatMeasurement(w,1,ctx.units)} x ${formatMeasurement(h,1,ctx.units)}`,dimensionAnchor:c2};
    }
    return {prompt,points,options:{Mode:"Corner"},pickConstraint:{kind:"cplane"},preview,
      step(input){
        if(input.kind==="finish")return {error:prompt};
        const p=input.kind==="point"?input.point:a?planeCoordinate(input.text,a):coordinate(input.text.trim(),ctx,ctx.plane.origin);
        if(!p||!finite(p))return {error:prompt};
        if(!a)return drafts([[...p]]);
        const d=sub(p,a),dx=dot(d,xHat!),dy=dot(d,yHat!);
        if(Math.abs(dx)<=eps||Math.abs(dy)<=eps)return {error:"Pick an opposite corner with nonzero width and length."};
        const w=Math.abs(dx),h=Math.abs(dy);
        const origin=add(a,add(mul(xHat!,Math.min(0,dx)),mul(yHat!,Math.min(0,dy))));
        const corners:[[number,number],[number,number],[number,number],[number,number]]=[[0,0],[w,0],[w,h],[0,h]];
        return {command:{type:"planar_srf_profile",profile:{bodyId:ctx.id,
          frame:{origin:unsignedZero(origin),xAxis:unsignedZero(xHat!),yAxis:unsignedZero(yHat!),normal:unsignedZero(up!)},
          outer:corners.map((start,i)=>({type:"line",start,end:corners[(i+1)%4]})),holes:[]}}};
      }};
  };
  return drafts([]);
}
