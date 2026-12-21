import { formatMeasurement, parseModelLength } from "../core/measurement";
import type { InteractivePreview } from "../types/blueprint";
import { dotPt, projectToCPlane, cplanePointToWorld, type CPlanePt as Pt } from "../viewport/cplane";
import type { ExactPointDefinitionV2 } from "./exactPointCommandV2";

type Context = Parameters<ExactPointDefinitionV2["start"]>[1];
type Draft = NonNullable<ReturnType<ExactPointDefinitionV2["start"]>>;
type Step = ReturnType<Draft["step"]>;
type Input = Parameters<Draft["step"]>[0];
type RectangleMode = "corners" | "center" | "3point";
const TOL=1e-9;
const minus=(a:Pt,b:Pt):Pt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const plus=(a:Pt,b:Pt):Pt=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const mul=(a:Pt,n:number):Pt=>[a[0]*n,a[1]*n,a[2]*n];
const norm=(a:Pt)=>Math.hypot(...a);
const xyz=([x,y,z]:Pt)=>({x:x===0?0:x,y:y===0?0:y,z:z===0?0:z});
const finite=(p:Pt)=>p.every(Number.isFinite);
const err=(error:string)=>({error});
const polyline=(ctx:Context,points:Pt[]):Step=>{
  if(!points.every(finite)||points.some((p,i)=>norm(minus(points[(i+1)%points.length]!,p))<=TOL)){
    return err("The corners coincide or cannot be represented at this location.");
  }
  return {command:{type:"polyline",id:ctx.id,closed:true,points:points.map(xyz)}};
};
const snapToPlane=(ctx:Context,a:Pt,p:Pt)=>{
  const frame={...ctx.plane,origin:a};
  const {u,v}=projectToCPlane(frame,p);
  return {frame,u,v};
};
function readWorldPoint(raw:string,ctx:Context):Pt|undefined{
  const fields=raw.trim().replace(/^w/i,"").split(",");
  if(fields.length!==3)return;
  const values=fields.map(s=>parseModelLength(s,ctx.units));
  return values.some(v=>v===null)?undefined:values as Pt;
}
const display=(ctx:Context, kind:"Rectangle"|"Polygon", points:Pt[], anchor:Pt,
  dimensions:number[], guideLines:InteractivePreview["guideLines"]=[]):InteractivePreview=>({
    curves:points.length ? [{kind,closed:true,points:points.map(xyz)}] : [],
    meshes:[],markers:[],guideLines,dimensionLabel:dimensions.length?
      dimensions.map(d=>formatMeasurement(d,1,ctx.units)).join(" × "):undefined,dimensionAnchor:anchor,
  });

function rectangleSize(raw:string,ctx:Context):{width?:number;height?:number}|undefined{
  const named=[...raw.matchAll(/(?:^|\s)(width|height)\s*=\s*([^\s]+(?:\s+(?:mm|cm|m|ft|in)\b)?)(?=\s|$)/gi)];
  if(named.length){
    const output:{width?:number;height?:number}={};let matched=0;
    for(const m of named){
      if(raw.slice(matched,m.index).trim())return;
      const key=m[1]!.toLowerCase() as keyof typeof output;
      const distance=parseModelLength(m[2]!,ctx.units);
      if(output[key]!==undefined||distance===null||distance<=TOL)return;
      output[key]=distance;matched=m.index+m[0].length;
    }
    if(!raw.slice(matched).trim())return output;
    return;
  }
  const one=parseModelLength(raw,ctx.units);
  if(one!==null&&one>TOL)return {width:one};
  const pair=raw.split(/[\s,]+/).map(s=>parseModelLength(s,ctx.units));
  if(pair.length===2&&pair.every(v=>v!==null&&v>TOL))return {width:pair[0]!,height:pair[1]!};
}

export function rectangleExactPointStart(raw:string,ctx:Context):Draft|undefined {
  const token=raw.trim().toLowerCase().replace(/^_/,"");
  if(token!==""&&token!=="center"&&token!=="3point")return;
  const initial:RectangleMode=token==="center"?"center":token==="3point"?"3point":"corners";
  const rect=(mode:RectangleMode, chosen:Pt[]=[], fixedWidth?:number, fixedHeight?:number):Draft=>{
    const a=chosen[0],b=chosen[1];
    const prompt= !a ? mode==="center"?"Center point of rectangle:":"First corner of rectangle:"
      : mode==="3point" ? b?"Third corner of rectangle, or type the perpendicular height:":"Second corner on the first edge:"
      : fixedWidth!==undefined?"Other corner or enter height:":fixedHeight!==undefined?"Other corner or enter width:"
      : "Other corner, or enter width and height:";
    const construct=(candidate:Pt):{outline:Pt[];dimensions:number[]}|undefined=>{
      if(!a||!finite(candidate))return;
      if(mode==="3point"){
        if(!b)return;
        const edge=minus(b,a), width=norm(edge);
        if(!(width>TOL))return;
        const direction=mul(edge,1/width), delta=minus(candidate,b);
        const across=minus(delta,mul(direction,dotPt(delta,direction))),height=norm(across);
        if(!(height>TOL))return;
        return {outline:[a,b,plus(b,across),plus(a,across)],dimensions:[width,height]};
      }
      const {frame,u,v}=snapToPlane(ctx,a,candidate);
      const x=fixedWidth===undefined?u:Math.sign(u||1)*fixedWidth/(mode==="center"?2:1);
      const y=fixedHeight===undefined?v:Math.sign(v||1)*fixedHeight/(mode==="center"?2:1);
      if(!(Math.abs(x)>TOL)||!(Math.abs(y)>TOL))return;
      const x0=mode==="center"?-Math.abs(x):0,y0=mode==="center"?-Math.abs(y):0;
      const x1=mode==="center"?Math.abs(x):x,y1=mode==="center"?Math.abs(y):y;
      return {outline:[[x0,y0],[x1,y0],[x1,y1],[x0,y1]].map(([u,v])=>cplanePointToWorld(frame,u!,v!)),
        dimensions:[Math.abs(x1-x0),Math.abs(y1-y0)]};
    };
    const commit=(candidate:Pt)=>{
      const value=construct(candidate);
      return value?polyline(ctx,value.outline):err("Choose a distinct corner with nonzero width and height.");
    };
    const pick=(p:Pt):Step=>{
      if(!finite(p))return err("Choose a finite rectangle point.");
      if(!a)return rect(mode,[p]);
      if(mode==="3point"&&!b)return norm(minus(p,a))>TOL?
        rect(mode,[a,p]):err("The first edge needs two distinct points.");
      return commit(p);
    };
    return {
      prompt,points:chosen,
      ...(!a?{options:{Center:mode==="center"?"Yes":"No","3Point":mode==="3point"?"Yes":"No"}}:{}),
      ...(a&&mode!=="3point"&&fixedWidth===undefined&&fixedHeight===undefined?{
        constrainPoint(candidate:Pt,shift:boolean):Pt{
          if(!shift)return candidate;
          const {frame,u,v}=snapToPlane(ctx,a,candidate),size=Math.max(Math.abs(u),Math.abs(v));
          return cplanePointToWorld(frame,u<0?-size:size,v<0?-size:size);
        },
      }:{}),
      preview(p){
        if(!a)return null;
        if(mode==="3point"&&!b){
          return display(ctx,"Rectangle",[],p,[norm(minus(p,a))],[{from:a,to:p,dashed:true}]);
        }
        const value=construct(p);
        return value?display(ctx,"Rectangle",value.outline,p,value.dimensions,[{from:b??a,to:p,dashed:true}]):null;
      },
      step(input:Input){
        if(input.kind==="point")return pick(input.point);
        if(input.kind==="finish")return err(prompt);
        const text=input.text.trim(), lower=text.toLowerCase().replace(/^_/,"");
        if(!a&&/^(?:center|3point)(?:=(?:yes|no))?$/.test(lower)){
          const asked=lower.startsWith("center")?"center":"3point";
          return rect(lower.endsWith("=no")?"corners":asked);
        }
        const p=readWorldPoint(text,ctx);
        if(p)return pick(p);
        if(!a)return err(prompt);
        if(mode==="3point"){
          if(!b)return err(prompt);
          const height=parseModelLength(text.replace(/^height\s*=\s*/i,""),ctx.units);
          if(height===null||Math.abs(height)<=TOL)return err(prompt);
          const edge=minus(b,a), dir=mul(edge,1/norm(edge));
          const seed=Math.abs(dotPt(ctx.plane.yAxis,dir))<.9?ctx.plane.yAxis:ctx.plane.xAxis;
          const normal=minus(seed,mul(dir,dotPt(seed,dir)));
          if(!(norm(normal)>TOL))return err(prompt);
          return commit(plus(b,mul(normal,height/norm(normal))));
        }
        const size=rectangleSize(text,ctx);
        if(!size)return err(prompt);
        if(!text.includes("=")&&size.width!==undefined&&size.height===undefined&&fixedWidth!==undefined){
          size.height=size.width;size.width=fixedWidth;
        }
        const width=size.width??fixedWidth,height=size.height??fixedHeight;
        if(width===undefined||height===undefined)return rect(mode,chosen,width,height);
        const frame={...ctx.plane,origin:a};
        return rect(mode,chosen,width,height).step({kind:"point",point:cplanePointToWorld(frame,width,height)});
      },
    };
  };
  return rect(initial);
}

const count=(s:string)=>{
  if(!/^\d{1,4}$/.test(s))return;
  const n=Number(s);
  return n>=3&&n<=1024?n:undefined;
};
export function polygonExactPointStart(raw:string,ctx:Context):Draft|undefined {
  const input=raw.trim(), init=/^_?(?:numsides|sides)\s*=\s*(\d{1,4})$/i.exec(input);
  const starting=init&&count(init[1]!);
  if(input&&!starting)return;
  const draft=(sides?:number,center?:Pt):Draft=>{
    const prompt=!sides?"Number of sides (3–1024) <6>:":
      !center?"Center point of polygon:":"Vertex point or radius:";
    const outline=(p:Pt):{corners:Pt[];r:number}|undefined=>{
      if(!sides||!center||!finite(p))return;
      const {frame,u,v}=snapToPlane(ctx,center,p), r=Math.hypot(u,v);
      if(!(r>TOL)||!Number.isFinite(r))return;
      // Rotate the first picked radius in its authored CPlane. These are
      // actual vertices submitted to Rust, not a smoothed/display fit.
      const corners=Array.from({length:sides},(_,i)=>{
        if(i===0)return cplanePointToWorld(frame,u,v);
        const theta=2*Math.PI*i/sides, cos=Math.cos(theta), sin=Math.sin(theta);
        return cplanePointToWorld(frame,u*cos-v*sin,u*sin+v*cos);
      });
      return {corners,r};
    };
    const pick=(p:Pt):Step=>{
      if(!sides||!finite(p))return err(prompt);
      if(!center)return draft(sides,p);
      const prepared=outline(p);
      return prepared?polyline(ctx,prepared.corners):err("Choose a nonzero inscribed radius.");
    };
    return {
      prompt,points:center?[center]:[],canFinish:!sides,
      preview(p){
        const value=outline(p);
        return value&&center?display(ctx,"Polygon",value.corners,p,[value.r],[{from:center,to:p,dashed:true}]):null;
      },
      step(step){
        if(step.kind==="point")return pick(step.point);
        if(step.kind==="finish")return sides?err(prompt):draft(6);
        const input=step.text.trim();
        const n=count(input.replace(/^_?(?:numsides|sides)\s*=\s*/i,""));
        if(!sides || /^_?(?:numsides|sides)\s*=/i.test(input))return n?draft(n,center):err(prompt);
        const p=readWorldPoint(input,ctx);
        if(p)return pick(p);
        if(!center)return err(prompt);
        const r=parseModelLength(input.replace(/^radius\s*=\s*/i,""),ctx.units);
        if(r===null||r<=TOL)return err(prompt);
        const orientation=step.cursor&&snapToPlane(ctx,center,step.cursor);
        const len=orientation&&Math.hypot(orientation.u,orientation.v);
        return len&&len>TOL
          ?pick(cplanePointToWorld(orientation.frame,r*orientation.u/len,r*orientation.v/len))
          :pick(cplanePointToWorld({...ctx.plane,origin:center},r,0));
      },
    };
  };
  return draft(starting||undefined);
}

export const rectanglePolygonExactPointCommandsV2:Readonly<Record<"Rectangle"|"Polygon",ExactPointDefinitionV2>>={
  Rectangle:{start:rectangleExactPointStart},
  Polygon:{start:polygonExactPointStart},
};
