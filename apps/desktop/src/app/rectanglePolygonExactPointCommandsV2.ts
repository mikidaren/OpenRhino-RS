import { formatMeasurement, parseModelLength } from "../core/measurement";
import type { InteractivePreview } from "../types/blueprint";
import { dotPt, projectToCPlane, cplanePointToWorld, cplaneZAxis, type CPlanePt as Pt } from "../viewport/cplane";
import type { ExactPointDefinitionV2 } from "./exactPointCommandV2";
import {typedExactInputPointV2} from "./pathExactPointCommandsV2";

type Context = Parameters<ExactPointDefinitionV2["start"]>[1];
type Draft = NonNullable<ReturnType<ExactPointDefinitionV2["start"]>>&{planePolicy:"plane"|"free"};
type Step = ReturnType<Draft["step"]>;
type Input = Parameters<Draft["step"]>[0];
type RectangleMode = "corners" | "center" | "3point" | "vertical" | "rounded";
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

const rectOption=/^(center|3point|vertical|rounded)(?:=(yes|no))?$/;
const directed=(d:Dimension,aim:number)=>d.signed?d.length:Math.sign(aim||1)*d.length;
const ROUNDED_KNOTS=[0,0,0,1,1,2,2,3,3,4,4,5,5,6,6,7,7,8,8,8];
function clampFilletRadius(r:number,w:number,h:number):number{
  const maxR=Math.min(w,h)*0.499;
  return Math.max(TOL,Math.min(r,maxR));
}
function roundedRectGeometry(frame:Context["plane"],u0:number,v0:number,u1:number,v1:number,rawRadius:number){
  const minU=Math.min(u0,u1),maxU=Math.max(u0,u1),minV=Math.min(v0,v1),maxV=Math.max(v0,v1);
  const w=maxU-minU,h=maxV-minV;
  const r=clampFilletRadius(rawRadius,w,h);
  const pt=(u:number,v:number,weight=1):[number,number,number,number]=>{
    const p=cplanePointToWorld(frame,u,v);
    return [p[0]===0?0:p[0],p[1]===0?0:p[1],p[2]===0?0:p[2],weight];
  };
  const midU=(minU+maxU)/2,midV=(minV+maxV)/2;
  const controls:[number,number,number,number][]=[
    // Bottom edge: P0 -> mid -> P1
    pt(minU+r,minV),pt(midU,minV),pt(maxU-r,minV),
    // Bottom-right arc: P1 -> C_br -> P2
    pt(maxU,minV,Math.SQRT1_2),pt(maxU,minV+r),
    // Right edge: P2 -> mid -> P3
    pt(maxU,midV),pt(maxU,maxV-r),
    // Top-right arc: P3 -> C_tr -> P4
    pt(maxU,maxV,Math.SQRT1_2),pt(maxU-r,maxV),
    // Top edge: P4 -> mid -> P5
    pt(midU,maxV),pt(minU+r,maxV),
    // Top-left arc: P5 -> C_tl -> P6
    pt(minU,maxV,Math.SQRT1_2),pt(minU,maxV-r),
    // Left edge: P6 -> mid -> P7
    pt(minU,midV),pt(minU,minV+r),
    // Bottom-left arc: P7 -> C_bl -> P0
    pt(minU,minV,Math.SQRT1_2),pt(minU+r,minV),
  ];
  const sample:Pt[]=[];
  const arcSteps=8;
  const pushArc=(cu:number,cv:number,startAngle:number)=>{
    for(let i=0;i<=arcSteps;i++){
      const a=startAngle+(Math.PI/2)*(i/arcSteps);
      sample.push(cplanePointToWorld(frame,cu+r*Math.cos(a),cv+r*Math.sin(a)));
    }
  };
  pushArc(maxU-r,minV+r,-Math.PI/2);
  pushArc(maxU-r,maxV-r,0);
  pushArc(minU+r,maxV-r,Math.PI/2);
  pushArc(minU+r,minV+r,Math.PI);
  return {controls,sample,radius:r,width:w,height:h};
}

export function rectangleExactPointStart(raw:string,ctx:Context):Draft|undefined {
  const token=raw.trim().toLowerCase().replace(/^_/,"");
  const option=rectOption.exec(token);
  if(token&&!option)return;
  const initial=option&&option[2]!=="no"?option[1] as RectangleMode:"corners";
  const up=cplaneZAxis(ctx.plane);

  const rect=(mode:RectangleMode, chosen:Pt[]=[], fixedWidth?:Dimension, fixedHeight?:Dimension, beforeSize?:Draft):Draft=>{
    const [a,b]=chosen;
    const vertical=mode==="vertical", edged=vertical||mode==="3point", rounded=mode==="rounded";
    const prompt= !a ? mode==="center"?"Center point of rectangle:":"First corner of rectangle:"
      : rounded && b ? "Fillet radius (pick, type length, or Enter for default):"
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
    const roundedBox=(corner2:Pt)=>{
      const {frame,u,v}=snapToPlane(ctx,a!,corner2);
      if(!(Math.abs(u)>TOL)||!(Math.abs(v)>TOL))return;
      return {frame,u,v,w:Math.abs(u),h:Math.abs(v)};
    };
    const roundedRadiusFromPoint=(box:{frame:Context["plane"];u:number;v:number;w:number;h:number},p:Pt)=>{
      const {u:pu,v:pv}=projectToCPlane(box.frame,p);
      const minU=Math.min(0,box.u),maxU=Math.max(0,box.u),minV=Math.min(0,box.v),maxV=Math.max(0,box.v);
      const raw=Math.min(
        Math.hypot(pu-minU,pv-minV),Math.hypot(pu-maxU,pv-minV),
        Math.hypot(pu-maxU,pv-maxV),Math.hypot(pu-minU,pv-maxV),
      );
      return clampFilletRadius(raw,box.w,box.h);
    };
    const emitRounded=(corner2:Pt,radius:number):Step=>{
      const box=roundedBox(corner2);
      if(!box)return err("Choose a distinct corner with nonzero width and height.");
      const g=roundedRectGeometry(box.frame,0,0,box.u,box.v,radius);
      return {command:{type:"nurbs_curve",id:ctx.id,degree:2,knots:ROUNDED_KNOTS,controls:g.controls,closed:true}};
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
      if(rounded){
        if(!b){
          const box=roundedBox(p);
          return box?rect(mode,[a,cplanePointToWorld(box.frame,box.u,box.v)]):err("Choose a distinct corner with nonzero width and height.");
        }
        const box=roundedBox(b);
        return box?emitRounded(b,roundedRadiusFromPoint(box,p)):err("Choose a distinct corner with nonzero width and height.");
      }
      if(edged&&!b){
        const end=endOfBase(p);
        return norm(minus(end,a))>TOL?rect(mode,[a,end]):err("The first edge needs two distinct points.");
      }
      return commit(p);
    };
    const draft:Draft={
      prompt,points:chosen,planePolicy:mode==="3point"?"free":"plane",canFinish:rounded&&!!a&&!!b,
      ...(vertical&&b?{pickConstraint:{kind:"surface-distance",basePoint:b,axis:up}}:{}),
      options:a?{Undo:""}:{Center:mode==="center"?"Yes":"No","3Point":mode==="3point"?"Yes":"No",Vertical:vertical?"Yes":"No",Rounded:rounded?"Yes":"No"},
      ...(a&&!edged&&!fixedWidth&&!fixedHeight&&!(rounded&&b)?{
        constrainPoint(candidate:Pt,shift:boolean):Pt{
          if(!shift)return candidate;
          const {frame,u,v}=snapToPlane(ctx,a,candidate),size=Math.max(Math.abs(u),Math.abs(v));
          return cplanePointToWorld(frame,u<0?-size:size,v<0?-size:size);
        },
      }:{}),
      preview(p){
        if(!a)return null;
        if(rounded){
          if(!b){
            const box=roundedBox(p);
            if(!box)return null;
            const g=roundedRectGeometry(box.frame,0,0,box.u,box.v,Math.min(box.w,box.h)*0.15);
            return display(ctx,"Rectangle",g.sample,p,[g.width,g.height],[{from:a,to:p,dashed:true}]);
          }
          const box=roundedBox(b);
          if(!box)return null;
          const g=roundedRectGeometry(box.frame,0,0,box.u,box.v,roundedRadiusFromPoint(box,p));
          return display(ctx,"Rectangle",g.sample,p,[g.radius],[{from:b,to:p,dashed:true}]);
        }
        if(edged&&!b){
          const end=endOfBase(p);
          return display(ctx,"Rectangle",[],end,[norm(minus(end,a))],[{from:a,to:end,dashed:true}]);
        }
        const value=construct(p);
        return value?display(ctx,"Rectangle",value.outline,p,value.dimensions,[{from:b??a,to:p,dashed:true}]):null;
      },
      step(input:Input){
        if(input.kind==="point")return pick(input.point);
        if(input.kind==="finish"){
          if(rounded&&a&&b){
            const box=roundedBox(b);
            if(box)return emitRounded(b,Math.min(box.w,box.h)*0.15);
          }
          return err(prompt);
        }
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
        if(rounded&&b){
          const r=parseModelLength(text.replace(/^_?(?:radius|r)\s*=\s*/i,""),ctx.units);
          if(r===null||!(r>0)||!Number.isFinite(r))return err("Enter a positive fillet radius or press Enter for default.");
          return emitRounded(b,r);
        }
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
type PolygonMode="inscribed"|"circumscribed"|"edge"|"star";
type PolygonOptions={sides?:number;mode:PolygonMode;flip:boolean};
const namedSides=/^_?(?:numsides|sides)\s*=\s*(\d{1,4})$/i;
const shortSides=/^(\d{1,4})s$/i;
const polygonMode=/^_?(?:(inscribed|circumscribed|edge|star)(?:\s*=\s*(yes|no))?|mode\s*=\s*_?(inscribed|circumscribed|star))$/i;

function polygonOption(input:string,config:PolygonOptions):PolygonOptions|undefined {
  const sides=namedSides.exec(input)??shortSides.exec(input);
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
  if(config.mode!=="inscribed"&&!config.sides)config.sides=config.mode==="star"?5:6;
  return polygonDraft(ctx,config);
}

function polygonDraft(ctx:Context,config:PolygonOptions,anchor?:Pt,starOuter?:Pt):Draft {
  const {mode,sides,flip}=config;
  const edge=mode==="edge",circumscribed=mode==="circumscribed",star=mode==="star";
  const prompt=!sides?"Number of sides (3–1024) <6>:":star?
    !anchor?"Center point of star:":starOuter?"Inner radius point (or press Enter for default):":"Outer radius point of star:":
    edge?anchor?"End of polygon edge (pick or type length):":"Start of polygon edge:":
    !anchor?"Center point of polygon:":circumscribed?"Edge midpoint or apothem:":"Vertex point or radius:";
  const starOutline=(outerPt:Pt,innerRadius?:number):{corners:Pt[];outer:number;inner:number}|undefined=>{
    if(!sides||!anchor||!finite(outerPt))return;
    const {frame,u,v}=snapToPlane(ctx,anchor,outerPt),outer=Math.hypot(u,v);
    if(!(outer>TOL)||!Number.isFinite(outer))return;
    const inner=innerRadius??outer*0.5;
    if(!(inner>TOL)||!Number.isFinite(inner))return;
    const baseAngle=Math.atan2(v,u);
    const step=Math.PI/sides;
    const corners=Array.from({length:sides*2},(_,i)=>{
      const r=i%2===0?outer:inner;
      const a=baseAngle+i*step;
      return cplanePointToWorld(frame,r*Math.cos(a),r*Math.sin(a));
    });
    return {corners,outer,inner};
  };
  const outline=(p:Pt):{corners:Pt[];size:number}|undefined=>{
    if(!sides||!anchor||!finite(p))return;
    if(star){
      if(starOuter){
        const {u,v}=snapToPlane(ctx,anchor,p),inner=Math.hypot(u,v);
        const s=starOutline(starOuter,inner);
        return s&&{corners:s.corners,size:s.inner};
      }
      const s=starOutline(p);
      return s&&{corners:s.corners,size:s.outer};
    }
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
    if(star&&!starOuter){
      const {frame,u,v}=snapToPlane(ctx,anchor,p);
      return Math.hypot(u,v)>TOL?polygonDraft(ctx,config,anchor,cplanePointToWorld(frame,u,v)):err("Choose a nonzero outer radius.");
    }
    const prepared=outline(p);
    return prepared?polyline(ctx,prepared.corners):err(edge?"Choose a distinct edge endpoint.":star?"Choose a nonzero inner radius.":"Choose a nonzero radius.");
  };
  return {
    prompt,points:anchor?(starOuter?[anchor,starOuter]:[anchor]):[],canFinish:!sides||(star&&!!anchor&&!!starOuter),planePolicy:"plane",
    rebaseEmpty:next=>polygonDraft(next,config),
    options:{NumSides:String(sides??(star?5:6)),Circumscribed:circumscribed?"Yes":"No",Edge:edge?"Yes":"No",Star:star?"Yes":"No",
      ...(edge?{Flip:flip?"Yes":"No"}:{}),...(anchor?{Undo:""}:{})},
    preview(p){
      const value=outline(p);
      return value&&anchor?display(ctx,"Polygon",value.corners,p,[value.size],[{from:anchor,to:p,dashed:true}]):null;
    },
    step(step){
      if(step.kind==="point")return pick(step.point);
      if(step.kind==="finish"){
        if(!sides)return polygonDraft(ctx,{...config,sides:star?5:6});
        if(star&&anchor&&starOuter){
          const s=starOutline(starOuter);
          return s?polyline(ctx,s.corners):err(prompt);
        }
        return err(prompt);
      }
      const input=step.text.trim();
      if(/^_?(u|undo)$/i.test(input)){
        if(starOuter)return polygonDraft(ctx,config,anchor);
        return anchor?polygonDraft(ctx,config):err(prompt);
      }
      const option=polygonOption(input,config);
      if(option)return polygonDraft(ctx,{...option,sides:option.sides??(option.mode!=="inscribed"?(option.mode==="star"?5:6):undefined)},
        (option.mode==="edge")===edge?anchor:undefined,option.mode==="star"?starOuter:undefined);
      if(!sides){
        const n=count(input);
        return n?polygonDraft(ctx,{...config,sides:n}):err(prompt);
      }
      const p=typedExactInputPointV2(input,ctx,starOuter??anchor);
      if(p)return pick(p);
      if(!anchor)return err(prompt);
      const radius=parseModelLength(input.replace(/^_?(?:radius|apothem|length|outer|inner)\s*=\s*/i,""),ctx.units);
      if(radius===null||radius<=TOL)return err(prompt);
      if(star&&starOuter){
        const s=starOutline(starOuter,radius);
        return s?polyline(ctx,s.corners):err("Choose a nonzero inner radius.");
      }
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
