import {formatMeasurement,parseModelLength} from "../core/measurement";
import type {InteractivePreview} from "../types/blueprint";
import {crossPt,dotPt} from "../viewport/cplane";
import type {ExactPointDefinitionV2} from "./exactPointCommandV2";
import type {ExactCurveCommandV2} from "./exactCurveV2";
import {exactPrimitiveV2Command} from "./exactPrimitiveV2";
import {typedExactInputPointV2} from "./pathExactPointCommandsV2";

type Pt=[number,number,number];
type Context=Parameters<ExactPointDefinitionV2["start"]>[1];
type Draft=NonNullable<ReturnType<ExactPointDefinitionV2["start"]>>&{planePolicy:"plane"|"free"};
type Input=Parameters<Draft["step"]>[0];
type Mode="centerCircle"|"diameter"|"circle3"|"centerArc"|"startArc"|"throughArc"|"directionArc"|"endDirectionArc"|"radiusArc";
type State={mode:Mode; points:Pt[]; clockwise:boolean; radius?:number; centerDiameter?:boolean};
type Shape={center:Pt; x:Pt; y:Pt; normal:Pt; radius:number; sweep?:number};

const TOL=1e-9, TAU=Math.PI*2, ANGLE_TOL=1e-10;
const finite=(p:Pt)=>p.every(Number.isFinite);
const xyz=([x,y,z]:Pt)=>({x,y,z});
const add=(a:Pt,b:Pt):Pt=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const scale=(a:Pt,f:number):Pt=>[a[0]*f,a[1]*f,a[2]*f];
const sub=(a:Pt,b:Pt)=>add(a,scale(b,-1));
const norm=(v:Pt)=>Math.hypot(...v);
const unit=(v:Pt):Pt|undefined=>{const n=norm(v);return n>TOL&&Number.isFinite(n)?scale(v,1/n):undefined;};
const positiveAngle=(angle:number)=>(angle+TAU)%TAU;
const angularTolerance=(radius:number)=>Math.max(ANGLE_TOL,TOL/radius);
function onPlane(v:Pt,n:Pt){return Math.abs(dotPt(v,n))<=Math.max(TOL,norm(v)*32*Number.EPSILON);}
function radial(v:Pt,n:Pt){
  return sub(v,scale(n,dotPt(v,n)));
}
function angleAt(v:Pt,s:Shape){return positiveAngle(Math.atan2(dotPt(v,s.y),dotPt(v,s.x)));}
function at(s:Shape,a:number){
  return add(s.center,scale(add(scale(s.x,Math.cos(a)),scale(s.y,Math.sin(a))),s.radius));
}
function shape(center:Pt,axis:Pt,normal:Pt,radius=norm(axis)):Shape|undefined{
  const x=unit(axis),n=unit(normal);
  if(!x||!n||!finite(center)||!(radius>TOL&&Number.isFinite(radius)))return;
  const y=unit(crossPt(n,x)); if(!y)return;
  return {center,x,y,normal:crossPt(x,y),radius};
}
function reversed(s:Shape):Shape{
  return {...s,y:scale(s.y,-1),normal:scale(s.normal,-1)};
}
function withEnd(s:Shape,end:Pt):Shape|undefined{
  const d=radial(sub(end,s.center),s.normal);
  if(!d||norm(d)<=TOL)return;
  const sweep=angleAt(d,s),t=angularTolerance(s.radius);
  if(sweep<=t||sweep>=TAU-t)return;
  return {...s,sweep};
}
function circleThrough(a:Pt,b:Pt,c:Pt):Shape|undefined{
  const first=sub(b,a),last=sub(c,a),u=unit(first),v=unit(last);
  if(!u||!v||norm(sub(b,c))<=TOL)return;
  const cross=crossPt(u,v);
  if(norm(cross)<=1e-10)return;
  const n=unit(cross); if(!n)return;
  const e=crossPt(n,u),cx=norm(first)/2,ly=dotPt(last,e);
  if(Math.abs(ly)<=TOL)return;
  const cy=(dotPt(last,last)-2*cx*dotPt(last,u))/(2*ly);
  const fromA=add(scale(u,cx),scale(e,cy)),center=add(a,fromA);
  const s=shape(center,scale(fromA,-1),n);
  if(!s)return;
  const tolerance=Math.max(TOL,s.radius*1e-10);
  return [a,b,c].every(p=>Math.abs(norm(sub(p,s.center))-s.radius)<=tolerance &&
    onPlane(sub(p,s.center),s.normal))?s:undefined;
}
function throughArc(a:Pt,end:Pt,through:Pt){
  const s=circleThrough(a,end,through); if(!s)return;
  const inside=angleAt(sub(through,s.center),s),last=angleAt(sub(end,s.center),s);
  const oriented=inside<last?s:reversed(s);
  const arc=withEnd(oriented,end);
  if(!arc)return;
  const t=angularTolerance(arc.radius),throughAngle=angleAt(sub(through,arc.center),arc);
  return throughAngle>t&&throughAngle<arc.sweep!-t?arc:undefined;
}
function tangentArc(a:Pt,end:Pt,tangentPoint:Pt,n:Pt){
  const tangent=radial(sub(tangentPoint,a),n),chord=radial(sub(end,a),n);
  const t=tangent&&unit(tangent);
  if(!t||!chord||norm(chord)<=TOL)return;
  const side=crossPt(n,t),denominator=2*dotPt(chord,side);
  if(Math.abs(denominator)<=Math.max(TOL,norm(chord)*1e-10))return;
  const offset=dotPt(chord,chord)/denominator,center=add(a,scale(side,offset));
  const c=shape(center,sub(a,center),offset<0?scale(n,-1):n);
  return c&&withEnd(c,end);
}
function radiusArc(a:Pt,b:Pt,pointer:Pt,r:number,n:Pt){
  const chord=radial(sub(b,a),n),axis=chord&&unit(chord);
  if(!chord||!axis||r<norm(chord)/2)return;
  const half=norm(chord)/2,mid=add(a,scale(chord,.5));
  const offset=Math.sqrt((r-half)*(r+half)),side=crossPt(n,axis);
  if(!Number.isFinite(offset))return;
  const choices=(offset===0?[0]:[offset,-offset]).flatMap(d=>{
    const c=add(mid,scale(side,d)),s=shape(c,sub(a,c),n,r);
    return s?[withEnd(s,b),withEnd(reversed(s),b)]:[];
  }).filter((s):s is Shape=>!!s);
  // Evaluate the actual candidate spans, not just the chord or a projected box.
  const distance=(s:Shape)=>{
    const theta=angleAt(sub(pointer,s.center),s);
    return theta<=s.sweep!?norm(sub(pointer,at(s,theta))):Math.min(norm(sub(pointer,a)),norm(sub(pointer,b)));
  };
  choices.sort((a0,b0)=>distance(a0)-distance(b0));
  if(choices.length<2||Math.abs(distance(choices[0])-distance(choices[1]))<=TOL)return;
  return choices[0];
}
function toCommand(s:Shape,id:string):ExactCurveCommandV2|undefined{
  const frame={origin:xyz(s.center),x_axis:xyz(s.x),y_axis:xyz(s.y),normal:xyz(s.normal)};
  const placed=exactPrimitiveV2Command({kind:"Sphere",radius:s.radius},id,frame);
  if(!placed)return;
  const common={id,placement:placed.placement,radius:s.radius};
  return s.sweep===undefined?{type:"circle",...common}:{type:"arc",...common,angles:{min:0,max:s.sweep}};
}

function prompt(s:State){
  const num=s.points.length;
  switch(s.mode){
    case "centerCircle":return num?(s.centerDiameter?"Diameter (pick point or type length):":"Radius (pick point or type length):"):"Center of circle (Diameter/3Point):";
    case "diameter":return num?"End of diameter (pick point or type a length along cursor):":"Start of diameter:";
    case "circle3":return ["First point on circle:","Second point on circle:","Third point on circle:"][num];
    case "centerArc":return ["Center of arc (StartPoint):","Start of arc:","End of arc or angle in degrees:"][num];
    case "startArc":return ["Start of arc:","End of arc (Direction):","Point on arc (Direction/Radius):"][num];
    case "throughArc":return ["Start of arc:","Point on arc:","End of arc:"][num];
    case "directionArc":return ["Start of arc:","Tangent direction at start:","End of arc:"][num];
    case "endDirectionArc":return ["Start of arc:","End of arc:","Tangent direction at start:"][num];
    case "radiusArc":return num<2?["Start of arc:","End of arc:"][num]:s.radius?"Pick the desired arc:":"Type the arc radius:";
  }
}
function geometry(s:State,p:Pt,n:Pt,frameX:Pt):Shape|undefined{
  const [a,b]=s.points;
  switch(s.mode){
    case "centerCircle":{
      const d=a&&radial(sub(p,a),n);return d&&shape(a,frameX,n,norm(d));
    }
    case "diameter":{
      const d=a&&radial(sub(p,a),n);
      return d&&shape(add(a,scale(d,.5)),frameX,n,norm(d)/2);
    }
    case "circle3":return a&&b?circleThrough(a,b,p):undefined;
    case "centerArc":{
      const d=a&&b&&radial(sub(b,a),n),c=d&&shape(a,d,n);
      return c&&withEnd(s.clockwise?reversed(c):c,p);
    }
    case "startArc":return a&&b?throughArc(a,b,p):undefined;
    case "throughArc":return a&&b?throughArc(a,p,b):undefined;
    case "directionArc":return a&&b?tangentArc(a,p,b,n):undefined;
    case "endDirectionArc":return a&&b?tangentArc(a,b,p,n):undefined;
    case "radiusArc":return a&&b&&s.radius?radiusArc(a,b,p,s.radius,n):undefined;
  }
}
function options(s:State):Record<string,string>{
  switch(s.mode){
    case "centerCircle":return s.points.length?{Diameter:s.centerDiameter?"Yes":"No"}:{Diameter:"", "3Point":""};
    case "centerArc":return s.points.length?{Direction:s.clockwise?"CW":"CCW"}:{StartPoint:"", Direction:s.clockwise?"CW":"CCW"};
    case "startArc":return s.points.length===1?{Direction:""}:s.points.length===2?{Direction:"",Radius:""}:{};
    default:return {};
  }
}
function renderPreview(s:State,p:Pt,n:Pt,x:Pt,units:Context["units"]):InteractivePreview|null{
  const points=s.points;
  if(!points.length||!finite(p))return null;
  const ghost=geometry(s,p,n,x),guideLines:InteractivePreview["guideLines"]=[];
  if(points.length>1)guideLines.push({from:points[0],to:points[1],dashed:true});
  guideLines.push({from:points[points.length-1]!,to:p,dashed:true});
  if(!ghost)return {curves:[],meshes:[],markers:points,guideLines};
  const end=ghost.sweep??TAU,steps=64;
  const samples=Array.from({length:ghost.sweep===undefined?steps:steps+1},(_,i)=>xyz(at(ghost,end*i/steps)));
  const r=formatMeasurement(ghost.radius,1,units);
  const label=(s.mode==="diameter"||s.centerDiameter)?formatMeasurement(2*ghost.radius,1,units):ghost.sweep===undefined?r:`${r} · ${(end*180/Math.PI).toFixed(1)}°`;
  return {curves:[{kind:ghost.sweep===undefined?"Circle":"Arc",points:samples,closed:ghost.sweep===undefined}],
    meshes:[],markers:points,guideLines,dimensionLabel:label,dimensionAnchor:p};
}

function build(context:Context,s:State,n:Pt,x:Pt):Draft{
  const planar = ["centerCircle","diameter","centerArc","radiusArc","directionArc","endDirectionArc"].includes(s.mode);
  const error=(message:string)=>({error:message});
  const update=(more:Partial<State>)=>build(context,{...s,...more},n,x);
  const apply=(g:Shape|undefined)=>{
    const command=g&&toCommand(g,context.id);
    return command?{command}:error("Pick distinct points that define a valid circle or arc.");
  };
  function step(input:Input){
    const [a,b]=s.points,num=s.points.length;
    if(input.kind==="finish")return error(prompt(s));
    if(input.kind==="text"){
      const text=input.text.trim().replace(/^_/,"");
      if(!num&&s.mode==="centerCircle"&&/^(?:diameter|2point)$/i.test(text))return update({mode:"diameter"});
      if(!num&&s.mode==="centerCircle"&&/^3point$/i.test(text))return update({mode:"circle3"});
      if(!num&&s.mode==="centerArc"&&/^startpoint$/i.test(text))return update({mode:"startArc"});
      const coordinate=typedExactInputPointV2(text,context,s.points[s.points.length-1]);
      if(coordinate)return pick(coordinate);
      if(s.mode==="centerArc"){
        const d=/^(?:direction(?:\s*=\s*(cw|ccw))?|(cw|ccw))$/i.exec(text);
        if(d){const v=(d[1]??d[2])?.toLowerCase();return update({clockwise:v===undefined?!s.clockwise:v==="cw"});}
        if(a&&b){
          const angleText=text.replace(/^angle\s*=\s*/i,"").replace(/°$/,"").trim();
          if(!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(angleText))return error(prompt(s));
          const degrees=Number(angleText),sweep=Math.abs(degrees)*Math.PI/180;
          const clockwise=degrees<0||(!/^[+-]/.test(angleText)&&s.clockwise);
          const v=radial(sub(b,a),n),r=v&&norm(v);
          if(!r||!Number.isFinite(sweep)||sweep<=angularTolerance(r)||sweep>=TAU-angularTolerance(r))
            return error("Enter a nonzero arc sweep smaller than 360 degrees.");
          const c=shape(a,v!,clockwise?scale(n,-1):n);
          return apply(c&&{...c,sweep});
        }
      }
      if(s.mode==="centerCircle"&&a){
        if(/^diameter$/i.test(text))return update({centerDiameter:!s.centerDiameter});
        const named=/^(radius|diameter)\s*=\s*/i.exec(text);
        const d=parseModelLength(named?text.slice(named[0].length):text,context.units);
        const diameter=named?named[1].toLowerCase()==="diameter":s.centerDiameter;
        return d!==null&&d>TOL?apply(shape(a,x,n,diameter?d/2:d)):error("Enter a positive finite radius or diameter.");
      }
      if(s.mode==="diameter"&&a){
        const d=parseModelLength(text.replace(/^diameter\s*=\s*/i,""),context.units);
        const cursor=input.cursor, v=cursor&&radial(sub(cursor,a),n), direction=v&&unit(v);
        if(d===null||d<=TOL||!direction)return error("Aim the cursor in the diameter direction and enter a positive length.");
        return apply(shape(add(a,scale(direction,d/2)),x,n,d/2));
      }
      if(s.mode==="startArc"&&a&&/^direction$/i.test(text))return update({mode:b?"endDirectionArc":"directionArc"});
      if(a&&b&&((s.mode==="startArc"&&/^radius(?:\s*=\s*.+)?$/i.test(text))||s.mode==="radiusArc")){
        if(/^radius$/i.test(text))return update({mode:"radiusArc"});
        const radius=parseModelLength(text.replace(/^radius\s*=\s*/i,""),context.units);
        if(radius===null||radius<TOL||radius<norm(sub(b,a))/2)return error("Radius must be at least half the endpoint distance.");
        return update({mode:"radiusArc",radius});
      }
      return error(prompt(s));
    }
    return pick(input.point);
  }
  function pick(point:Pt){
    const [a]=s.points,num=s.points.length;
    if(!finite(point))return error("Pick a finite point.");
    const p=planar&&a?add(a,radial(sub(point,a),n)):point;
    if(s.points.some(q=>norm(sub(p,q))<=TOL))return error("Pick a different point.");
    if(!num)return update({points:[p]});
    const needsThird=s.mode!=="centerCircle"&&s.mode!=="diameter";
    if(num===1&&needsThird)return update({points:[a,p]});
    return apply(geometry(s,p,n,x));
  }
  const plane={...context.plane,origin:planar&&s.points[0]?s.points[0]:context.plane.origin};
  return {prompt:prompt(s),points:s.points,options:options(s),plane,planePolicy:planar?"plane":"free",step,preview:p=>renderPreview(s,planar&&s.points[0]?add(s.points[0],radial(sub(p,s.points[0]),n)):p,n,x,context.units)};
}
const arcModes:Readonly<Record<string,Mode>>={
  center:"centerArc", startpoint:"startArc", "startpoint throughpoint":"throughArc", "startpoint direction":"directionArc",
  "startpoint enddirection":"endDirectionArc", "startpoint radius":"radiusArc",
};
function definition(mode:Mode,kind:"Circle"|"Arc"):ExactPointDefinitionV2{
  return {start(raw,context){
    const tokens=raw.trim().toLowerCase().split(/\s+/).filter(Boolean).map(t=>t.replace(/^_/,"")).join(" ");
    let state:State={mode,points:[],clockwise:false};
    if(tokens){
      if(kind==="Circle"&&mode==="centerCircle"&&["diameter","2point","3point"].includes(tokens))
        state={...state,mode:tokens==="3point"?"circle3":"diameter"};
      else if(kind==="Arc"&&Object.prototype.hasOwnProperty.call(arcModes,tokens))
        state={...state,mode:arcModes[tokens]};
      else if(kind==="Arc"&&/^direction\s*=\s*(cw|ccw)$/.test(tokens))
        state={...state,clockwise:/=\s*cw$/.test(tokens)};
      else return;
    }
    const {xAxis,yAxis,origin}=context.plane;
    const x=unit(xAxis),n=unit(crossPt(xAxis,yAxis));
    if(!x||!n||!finite(origin))return;
    return build(context,state,n,x);
  }};
}
export const conicExactPointCommandsV2:Readonly<Record<string,ExactPointDefinitionV2>>={
  Circle:definition("centerCircle","Circle"),
  CircleDiameter:definition("diameter","Circle"),
  Circle3Pt:definition("circle3","Circle"),
  Arc:definition("centerArc","Arc"),
  ArcCenter:definition("centerArc","Arc"),
};
