import { formatMeasurement, parseModelLength } from "../core/measurement";
import type { InteractivePreview } from "../types/blueprint";
import { dotPt, projectToCPlane, cplanePointToWorld, cplaneZAxis, type CPlanePt as Pt } from "../viewport/cplane";
import type { ExactPointDefinitionV2 } from "./exactPointCommandV2";
import {typedExactInputPointV2} from "./pathExactPointCommandsV2";

type Context = Parameters<ExactPointDefinitionV2["start"]>[1];
type Draft = NonNullable<ReturnType<ExactPointDefinitionV2["start"]>>&{planePolicy:"plane"|"free"};
type Step = ReturnType<Draft["step"]>;
type Input = Parameters<Draft["step"]>[0];
type RectangleMode = "corners" | "center" | "3point" | "vertical";
type Dimension = {length:number;signed:boolean};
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
const display=(ctx:Context, kind:"Rectangle"|"Polygon", points:Pt[], anchor:Pt,
  dimensions:number[], guideLines:InteractivePreview["guideLines"]=[]):InteractivePreview=>({
    curves:points.length ? [{kind,closed:true,points:points.map(xyz)}] : [],
    meshes:[],markers:[],guideLines,dimensionLabel:dimensions.length?
      dimensions.map(d=>formatMeasurement(d,1,ctx.units)).join(" × "):undefined,dimensionAnchor:anchor,
  });

function dimension(text:string,ctx:Context):Dimension|undefined {
  const length=parseModelLength(text,ctx.units);
  if(length!==null&&Math.abs(length)>TOL)return {length,signed:/^[+-]/.test(text.trim())};
}

function rectangleSize(raw:string,ctx:Context):{width?:Dimension;height?:Dimension}|undefined{
  const named=[...raw.matchAll(/(?:^|\s)_?(width|height)\s*=\s*([^\s]+(?:\s+(?:mm|cm|m|ft|in)\b)?)(?=\s|$)/gi)];
  if(named.length){
    const output:{width?:Dimension;height?:Dimension}={};let matched=0;
    for(const m of named){
      if(raw.slice(matched,m.index).trim())return;
      const key=m[1]!.toLowerCase() as keyof typeof output;
      const value=dimension(m[2]!,ctx);
      if(output[key]!==undefined||!value)return;
      output[key]=value;matched=m.index+m[0].length;
    }
    if(!raw.slice(matched).trim())return output;
    return;
  }
  const one=dimension(raw,ctx);
  if(one)return {width:one};
  const pair=raw.replace(/([\d.])\s+(?=(?:mm|cm|m|ft|in)\b)/gi,"$1").split(/[\s,]+/).map(s=>dimension(s,ctx));
  if(pair.length===2&&pair[0]&&pair[1])return {width:pair[0],height:pair[1]};
}

const rectOption=/^(center|3point|vertical)(?:=(yes|no))?$/;
const directed=(d:Dimension,aim:number)=>d.signed?d.length:Math.sign(aim||1)*d.length;

export function rectangleExactPointStart(raw:string,ctx:Context):Draft|undefined {
  const token=raw.trim().toLowerCase().replace(/^_/,"");
  const option=rectOption.exec(token);
  if(token&&!option)return;
  const initial=option&&option[2]!=="no"?option[1] as RectangleMode:"corners";
  const up=cplaneZAxis(ctx.plane);

  const rect=(mode:RectangleMode, chosen:Pt[]=[], fixedWidth?:Dimension, fixedHeight?:Dimension, beforeSize?:Draft):Draft=>{
    const [a,b]=chosen;
    const vertical=mode==="vertical", edged=vertical||mode==="3point";
    const prompt= !a ? mode==="center"?"Center point of rectangle:":"First corner of rectangle:"
      : edged ? b?vertical?"Height of vertical rectangle (pick or type):":"Third corner of rectangle, or type the perpendicular height:"
        :"Second corner on the first edge:"
      : fixedWidth!==undefined?"Other corner or enter height:":fixedHeight!==undefined?"Other corner or enter width:"
      : "Other corner, or enter width and height:";
    const edge=a&&b?minus(b,a):undefined,width=edge?norm(edge):0;
    const dir=edge?mul(edge,1/width):undefined;
    const acrossFrom=(p:Pt):Pt=>{
      const offset=minus(p,b!);
      return vertical?mul(up,dotPt(offset,up)):minus(offset,mul(dir!,dotPt(offset,dir!)));
    };
    const endOfBase=(p:Pt):Pt=>{
      if(!vertical)return p;
      const {frame,u,v}=snapToPlane(ctx,a!,p);
      return cplanePointToWorld(frame,u,v);
    };
    const construct=(candidate:Pt):{outline:Pt[];dimensions:number[]}|undefined=>{
      if(!a||!finite(candidate))return;
      if(edged){
        if(!b)return;
        const across=acrossFrom(candidate),height=norm(across);
        if(!(height>TOL))return;
        return {outline:[a,b,plus(b,across),plus(a,across)],dimensions:[width,height]};
      }
      const {frame,u,v}=snapToPlane(ctx,a,candidate);
      const divisor=mode==="center"?2:1;
      const x=fixedWidth?directed(fixedWidth,u)/divisor:u;
      const y=fixedHeight?directed(fixedHeight,v)/divisor:v;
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
      if(edged&&!b){
        const end=endOfBase(p);
        return norm(minus(end,a))>TOL?rect(mode,[a,end]):err("The first edge needs two distinct points.");
      }
      return commit(p);
    };
    const draft:Draft={
      prompt,points:chosen,planePolicy:mode==="3point"?"free":"plane",
      ...(vertical&&b?{pickConstraint:{kind:"surface-distance",basePoint:b,axis:up}}:{}),
      options:a?{Undo:""}:{Center:mode==="center"?"Yes":"No","3Point":mode==="3point"?"Yes":"No",Vertical:vertical?"Yes":"No"},
      ...(a&&!edged&&!fixedWidth&&!fixedHeight?{
        constrainPoint(candidate:Pt,shift:boolean):Pt{
          if(!shift)return candidate;
          const {frame,u,v}=snapToPlane(ctx,a,candidate),size=Math.max(Math.abs(u),Math.abs(v));
          return cplanePointToWorld(frame,u<0?-size:size,v<0?-size:size);
        },
      }:{}),
      preview(p){
        if(!a)return null;
        if(edged&&!b){
          const end=endOfBase(p);
          return display(ctx,"Rectangle",[],end,[norm(minus(end,a))],[{from:a,to:end,dashed:true}]);
        }
        const value=construct(p);
        return value?display(ctx,"Rectangle",value.outline,p,value.dimensions,[{from:b??a,to:p,dashed:true}]):null;
      },
      step(input:Input){
        if(input.kind==="point")return pick(input.point);
        if(input.kind==="finish")return err(prompt);
        const text=input.text.trim(),lower=text.toLowerCase().replace(/^_/,"");
        if(/^(u|undo)$/.test(lower))return beforeSize??(a?rect(mode,chosen.slice(0,-1)):err(prompt));
        const choice=rectOption.exec(lower);
        if(!a&&choice){
          const asked=choice[1] as RectangleMode;
          return rect(choice[2]==="no"?(mode===asked?"corners":mode):asked);
        }
        const p=typedExactInputPointV2(text,ctx,b??a);
        if(p)return pick(p);
        if(!a)return err(prompt);
        if(edged){
          if(!b||!dir)return err(prompt);
          const height=dimension(text.replace(/^_?height\s*=\s*/i,""),ctx);
          if(!height)return err(prompt);
          if(vertical){
            const aim=input.cursor?dotPt(minus(input.cursor,b),up):0;
            return commit(plus(b,mul(up,directed(height,Math.abs(aim)>TOL?aim:0))));
          }
          const seed=Math.abs(dotPt(ctx.plane.yAxis,dir))<.9?ctx.plane.yAxis:ctx.plane.xAxis;
          const canonical=minus(seed,mul(dir,dotPt(seed,dir)));
          const aimed=input.cursor&&!height.signed?acrossFrom(input.cursor):canonical;
          const normal=norm(aimed)>TOL?aimed:canonical;
          return commit(plus(b,mul(normal,height.length/norm(normal))));
        }
        const size=rectangleSize(text,ctx);
        if(!size)return err(prompt);
        if(!text.includes("=")&&size.width&&!size.height&&fixedWidth) {
          size.height=size.width;size.width=fixedWidth;
        }
        const nextWidth=size.width??fixedWidth,nextHeight=size.height??fixedHeight;
        const next=rect(mode,chosen,nextWidth,nextHeight,draft);
        return nextWidth&&nextHeight?next.step({kind:"point",point:input.cursor??a}):next;
      },
    };
    return draft;
  };
  return rect(initial);
}

const count=(s:string)=>{
  if(!/^\d{1,4}$/.test(s))return;
  const n=Number(s);
  return n>=3&&n<=1024?n:undefined;
};
type PolygonMode="inscribed"|"circumscribed"|"edge";
type PolygonOptions={sides?:number;mode:PolygonMode;flip:boolean};
const namedSides=/^_?(?:numsides|sides)\s*=\s*(\d{1,4})$/i;
const polygonMode=/^_?(?:(inscribed|circumscribed|edge)(?:\s*=\s*(yes|no))?|mode\s*=\s*_?(inscribed|circumscribed))$/i;

function polygonOption(input:string,config:PolygonOptions):PolygonOptions|undefined {
  const sides=namedSides.exec(input);
  if(sides){
    const n=count(sides[1]!);
    return n?{...config,sides:n}:undefined;
  }
  const choice=polygonMode.exec(input);
  if(choice){
    const mode=(choice[1]??choice[3]!).toLowerCase() as PolygonMode;
    return {...config,mode:choice[2]?.toLowerCase()==="no"?(config.mode===mode?"inscribed":config.mode):mode};
  }
  const flip=/^_?flip(?:\s*=\s*(yes|no))?$/i.exec(input);
  if(flip&&config.mode==="edge")return {...config,flip:flip[1]?flip[1].toLowerCase()==="yes":!config.flip};
}

export function polygonExactPointStart(raw:string,ctx:Context):Draft|undefined {
  let config:PolygonOptions={mode:"inscribed",flip:false};
  const input=raw.trim().replace(/\s*=\s*/g,"=");
  for(const token of input?input.split(/\s+/):[]){
    const next=polygonOption(token,config);
    if(!next)return;
    config=next;
  }
  if(config.mode!=="inscribed"&&!config.sides)config.sides=6;
  return polygonDraft(ctx,config);
}

function polygonDraft(ctx:Context,config:PolygonOptions,anchor?:Pt):Draft {
  const {mode,sides,flip}=config;
  const edge=mode==="edge",circumscribed=mode==="circumscribed";
  const prompt=!sides?"Number of sides (3–1024) <6>:":edge?
    anchor?"End of polygon edge (pick or type length):":"Start of polygon edge:":
    !anchor?"Center point of polygon:":circumscribed?"Edge midpoint or apothem:":"Vertex point or radius:";
  const outline=(p:Pt):{corners:Pt[];size:number}|undefined=>{
    if(!sides||!anchor||!finite(p))return;
    const {frame,u,v}=snapToPlane(ctx,anchor,p),size=Math.hypot(u,v);
    if(!(size>TOL)||!Number.isFinite(size))return;
    const half=Math.PI/sides;
    const hand=flip?-1:1;
    // For Edge the first two vertices are the specified segment. Its
    // perpendicular bisector locates the polygon center at its apothem.
    const inset=edge?hand/(2*Math.tan(half)):0;
    const x=edge?u/2-v*inset:0,y=edge?v/2+u*inset:0;
    const sample=(i:number)=>{
      if(edge&&i<=1)return i===0?anchor:cplanePointToWorld(frame,u,v);
      const t=edge?hand*2*half*i:(2*i-(circumscribed?1:0))*half;
      const [dx,dy]=edge?[-x,-y]:circumscribed?[u/Math.cos(half),v/Math.cos(half)]:[u,v];
      const cos=Math.cos(t),sin=Math.sin(t);
      return cplanePointToWorld(frame,x+dx*cos-dy*sin,y+dx*sin+dy*cos);
    };
    return {corners:Array.from({length:sides},(_,i)=>sample(i)),size};
  };
  const pick=(p:Pt):Step=>{
    if(!sides||!finite(p))return err(prompt);
    if(!anchor)return polygonDraft(ctx,config,p);
    const prepared=outline(p);
    return prepared?polyline(ctx,prepared.corners):err(edge?"Choose a distinct edge endpoint.":"Choose a nonzero radius.");
  };
  return {
    prompt,points:anchor?[anchor]:[],canFinish:!sides,planePolicy:"plane",
    rebaseEmpty:next=>polygonDraft(next,config),
    options:{NumSides:String(sides??6),Circumscribed:circumscribed?"Yes":"No",Edge:edge?"Yes":"No",
      ...(edge?{Flip:flip?"Yes":"No"}:{}),...(anchor?{Undo:""}:{})},
    preview(p){
      const value=outline(p);
      return value&&anchor?display(ctx,"Polygon",value.corners,p,[value.size],[{from:anchor,to:p,dashed:true}]):null;
    },
    step(step){
      if(step.kind==="point")return pick(step.point);
      if(step.kind==="finish")return sides?err(prompt):polygonDraft(ctx,{...config,sides:6});
      const input=step.text.trim();
      if(/^_?(u|undo)$/i.test(input))return anchor?polygonDraft(ctx,config):err(prompt);
      const option=polygonOption(input,config);
      if(option)return polygonDraft(ctx,{...option,sides:option.sides??(option.mode!=="inscribed"?6:undefined)},
        (option.mode==="edge")===edge?anchor:undefined);
      if(!sides){
        const n=count(input);
        return n?polygonDraft(ctx,{...config,sides:n}):err(prompt);
      }
      const p=typedExactInputPointV2(input,ctx,anchor);
      if(p)return pick(p);
      if(!anchor)return err(prompt);
      const radius=parseModelLength(input.replace(/^_?(?:radius|apothem|length)\s*=\s*/i,""),ctx.units);
      if(radius===null||radius<=TOL)return err(prompt);
      const orientation=step.cursor&&snapToPlane(ctx,anchor,step.cursor);
      const len=orientation&&Math.hypot(orientation.u,orientation.v);
      return len&&len>TOL
        ?pick(cplanePointToWorld(orientation.frame,radius*orientation.u/len,radius*orientation.v/len))
        :pick(cplanePointToWorld({...ctx.plane,origin:anchor},radius,0));
    },
  };
}

export const rectanglePolygonExactPointCommandsV2:Readonly<Record<"Rectangle"|"Polygon",ExactPointDefinitionV2>>={
  Rectangle:{start:rectangleExactPointStart},
  Polygon:{start:polygonExactPointStart},
};
