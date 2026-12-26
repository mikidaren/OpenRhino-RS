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
type CircleMeasure="Radius"|"Diameter"|"Circumference"|"Area";
type State={mode:Mode; points:Pt[]; clockwise:boolean; radius?:number; circleMeasure?:CircleMeasure;vertical?:boolean};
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
function verticalCircle(center:Pt,point:Pt,up:Pt,radius?:number,aim?:Pt):Shape|undefined{
  const delta=sub(point,center);
  const heading=unit(radial(delta,up))??(aim&&unit(radial(sub(aim,center),up)));
  // The bearing and the CPlane up-vector span the circle's plane. The
  // second point remains on the circle even when picked above the CPlane.
  return heading&&shape(center,delta,crossPt(heading,up),radius);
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
// Solve and check in the first point's local chart: a world-space center
// is rounded at survey coordinates but must not invalidate the same fit.
function circleThrough(first:Pt,last:Pt):Shape|undefined{
  const u=unit(first),v=unit(last);
  if(!u||!v||norm(sub(first,last))<=TOL)return;
  const cross=crossPt(u,v);
  if(norm(cross)<=1e-10)return;
  const n=unit(cross); if(!n)return;
  const e=crossPt(n,u),cx=norm(first)/2,ly=dotPt(last,e);
  if(Math.abs(ly)<=TOL)return;
  const cy=(dotPt(last,last)-2*cx*dotPt(last,u))/(2*ly);
  const center=add(scale(u,cx),scale(e,cy));
  const s=shape(center,scale(center,-1),n);
  if(!s)return;
  const tolerance=Math.max(TOL,s.radius*1e-10);
  return ([first,last] as const).every(p=>Math.abs(norm(sub(p,center))-s.radius)<=tolerance &&
    onPlane(sub(p,center),s.normal))?s:undefined;
}
function throughArc(a:Pt,end:Pt,through:Pt){
  const localEnd=sub(end,a),localThrough=sub(through,a),s=circleThrough(localEnd,localThrough); if(!s)return;
  const inside=angleAt(sub(localThrough,s.center),s),last=angleAt(sub(localEnd,s.center),s);
  const oriented=inside<last?s:reversed(s);
  const arc=withEnd(oriented,localEnd);
  if(!arc)return;
  const t=angularTolerance(arc.radius),throughAngle=angleAt(sub(localThrough,arc.center),arc);
  return throughAngle>t&&throughAngle<arc.sweep!-t?{...arc,center:add(a,arc.center)}:undefined;
}
function tangentArc(a:Pt,end:Pt,tangentPoint:Pt){
  const t=unit(sub(tangentPoint,a)),chord=sub(end,a);
  if(!t)return;
  const cross=crossPt(t,chord),n=unit(cross);
  if(!n)return;
  // The accepted tangent and chord define the plane. Work from the start
  // so a rounded world-space center cannot move either picked direction.
  const length=norm(chord),radius=(length/2)*(length/norm(cross));
  const center=scale(crossPt(n,t),radius),c=shape(center,scale(center,-1),n,radius);
  const arc=c&&withEnd(c,chord);
  return arc&&{...arc,center:add(a,arc.center)};
}
function radiusArc(a:Pt,b:Pt,pointer:Pt,r:number,n:Pt){
  const chord=sub(b,a),aim=sub(pointer,a),axis=unit(chord),half=norm(chord)/2;
  if(!axis||r<half)return;
  const spatial=!onPlane(chord,n);
  const normal=unit(spatial?crossPt(axis,aim):radial(n,axis));
  if(!normal)return;
  const mid=scale(chord,.5),target=radial(aim,normal);
  const offset=Math.sqrt((r-half)*(r+half)),side=crossPt(normal,axis);
  if(!Number.isFinite(offset))return;
  const choices=(offset===0?[0]:[offset,-offset]).flatMap(d=>{
    const c=add(mid,scale(side,d)),s=shape(c,scale(c,-1),normal,r);
    return s?[withEnd(s,chord),withEnd(reversed(s),chord)]:[];
  }).filter((s):s is Shape=>!!s);
  // Evaluate the actual candidate spans, not just the chord or a projected box.
  const distance=(s:Shape)=>{
    const theta=angleAt(sub(target,s.center),s);
    return theta<=s.sweep!?norm(sub(target,at(s,theta))):Math.min(norm(target),norm(sub(target,chord)));
  };
  choices.sort((a0,b0)=>distance(a0)-distance(b0));
  const [first,second]=choices;
  if(!first||!second)return;
  const tied=Math.abs(distance(first)-distance(second))<=TOL;
  if(tied&&!spatial)return;
  // A spatial side already fixes the plane; prefer the smaller sweep at a tie.
  const arc=tied&&second.sweep!<first.sweep!?second:first;
  return {...arc,center:add(a,arc.center)};
}
function toCommand(s:Shape,id:string):ExactCurveCommandV2|undefined{
  const frame={origin:xyz(s.center),x_axis:xyz(s.x),y_axis:xyz(s.y),normal:xyz(s.normal)};
  const placed=exactPrimitiveV2Command({kind:"Sphere",radius:s.radius},id,frame);
  if(!placed)return;
  const common={id,placement:placed.placement,radius:s.radius};
  return s.sweep===undefined?{type:"circle",...common}:{type:"arc",...common,angles:{min:0,max:s.sweep}};
}

const circleMeasures={radius:"Radius",diameter:"Diameter",circumference:"Circumference",area:"Area"} as const;
const verticalCircleOption=/^(?:vertical|v)(?:\s*=\s*(yes|no))?$/i;
function circleRadius(text:string,measure:CircleMeasure,units:Context["units"]){
  if(measure==="Area"){
    const area=/^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)\s*(?:(mm|cm|m|ft|in)\s*(?:²|\^2|2))?$/i.exec(text.trim());
    if(!area)return;
    const factor=parseModelLength(`1${area[2]??units}`)!;
    return Math.sqrt(Number(area[1])/Math.PI)*factor;
  }
  const length=parseModelLength(text,units);
  if(length===null)return;
  return length/(measure==="Diameter"?2:measure==="Circumference"?TAU:1);
}

function prompt(s:State){
  const num=s.points.length;
  switch(s.mode){
    case "centerCircle":return num?`${s.circleMeasure??"Radius"} (pick point or type ${s.circleMeasure==="Area"?"area":"length"}):`:
      s.vertical?"Center of vertical circle:":"Center of circle (Vertical/2Point/3Point/Circumference/Area):";
    case "diameter":return num?"End of diameter (pick point or type a length along cursor):":"Start of diameter:";
    case "circle3":return ["First point on circle:","Second point on circle:","Third point on circle:"][num];
    case "centerArc":return ["Center of arc (StartPoint):","Start of arc (pick point or type radius):","End of arc or angle in degrees:"][num];
    case "startArc":return ["Start of arc:","End of arc (Direction):","Point on arc (Direction/Radius):"][num];
    case "throughArc":return ["Start of arc:","Point on arc:","End of arc:"][num];
    case "directionArc":return ["Start of arc:","Tangent direction at start:","End of arc:"][num];
    case "endDirectionArc":return ["Start of arc:","End of arc:","Tangent direction at start:"][num];
    case "radiusArc":return num<2?["Start of arc:","End of arc:"][num]:s.radius?"Pick the desired arc:":"Type the arc radius:";
  }
}
function geometry(s:State,p:Pt,n:Pt,frameX:Pt,aim?:Pt):Shape|undefined{
  const [a,b]=s.points;
  switch(s.mode){
    case "centerCircle":{
      if(s.vertical)return a&&verticalCircle(a,p,n,undefined,aim);
      const d=a&&radial(sub(p,a),n);return d&&shape(a,frameX,n,norm(d));
    }
    case "diameter":{
      const d=a&&radial(sub(p,a),n);
      return d&&shape(add(a,scale(d,.5)),frameX,n,norm(d)/2);
    }
    case "circle3":{
      const local=a&&b&&circleThrough(sub(b,a),sub(p,a));
      return local&&{...local,center:add(a,local.center)};
    }
    case "centerArc":{
      const d=a&&b&&radial(sub(b,a),n),c=d&&shape(a,d,n);
      return c&&withEnd(s.clockwise?reversed(c):c,p);
    }
    case "startArc":return a&&b?throughArc(a,b,p):undefined;
    case "throughArc":return a&&b?throughArc(a,p,b):undefined;
    case "directionArc":return a&&b?tangentArc(a,p,b):undefined;
    case "endDirectionArc":return a&&b?tangentArc(a,b,p):undefined;
    case "radiusArc":return a&&b&&s.radius?radiusArc(a,b,p,s.radius,n):undefined;
  }
}
function options(s:State):Record<string,string>{
  const undo:Record<string,string>=s.points.length?{Undo:""}:{};
  switch(s.mode){
    case "centerCircle":return s.points.length?{Diameter:s.circleMeasure==="Diameter"?"Yes":"No",Circumference:"",Area:"",...undo}:
      {Vertical:s.vertical?"Yes":"No",...(!s.vertical?{Diameter:"","2Point":"","3Point":""}:{}),Circumference:"",Area:""};
    case "centerArc":return s.points.length?{Direction:s.clockwise?"CW":"CCW",...undo}:{StartPoint:"", Direction:s.clockwise?"CW":"CCW"};
    case "startArc":return s.points.length===1?{Direction:"",...undo}:s.points.length===2?{Direction:"",Radius:"",...undo}:{};
    default:return undo;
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
  const measure=s.mode==="diameter"?"Diameter":s.circleMeasure;
  const label=measure==="Diameter"?formatMeasurement(2*ghost.radius,1,units):
    measure==="Circumference"?formatMeasurement(TAU*ghost.radius,1,units):
    measure==="Area"?formatMeasurement(Math.PI*ghost.radius**2,2,units):
    ghost.sweep===undefined?r:`${r} · ${(end*180/Math.PI).toFixed(1)}°`;
  return {curves:[{kind:ghost.sweep===undefined?"Circle":"Arc",points:samples,closed:ghost.sweep===undefined}],
    meshes:[],markers:points,guideLines,dimensionLabel:label,dimensionAnchor:p};
}

function build(context:Context,s:State,n:Pt,x:Pt):Draft{
  const [start,end]=s.points;
  const planar=["centerCircle","diameter","centerArc","radiusArc"].includes(s.mode)&&
    !s.vertical&&!(s.mode==="radiusArc"&&start&&end&&!onPlane(sub(end,start),n));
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
      if(num&&/^(?:u|undo)$/i.test(text))return update({points:s.points.slice(0,-1),radius:undefined});
      if(!num&&s.mode==="centerCircle"){
        const vertical=verticalCircleOption.exec(text);
        if(vertical)return update({vertical:vertical[1]?vertical[1].toLowerCase()==="yes":!s.vertical});
        if(!s.vertical&&/^(?:diameter|2point)$/i.test(text))return update({mode:"diameter"});
        if(!s.vertical&&/^3point$/i.test(text))return update({mode:"circle3"});
      }
      if(!num&&s.mode==="centerArc"&&/^startpoint$/i.test(text))return update({mode:"startArc"});
      const coordinate=typedExactInputPointV2(text,context,s.points[s.points.length-1]);
      if(coordinate)return pick(coordinate,input.cursor);
      if(s.mode==="centerArc"){
        const d=/^(?:direction(?:\s*=\s*(cw|ccw))?|(cw|ccw))$/i.exec(text);
        if(d){const v=(d[1]??d[2])?.toLowerCase();return update({clockwise:v===undefined?!s.clockwise:v==="cw"});}
        if(a&&!b){
          const radius=parseModelLength(text.replace(/^radius\s*=\s*/i,""),context.units);
          const direction=input.cursor&&unit(radial(sub(input.cursor,a),n));
          if(radius===null||radius<=TOL||!direction)return error("Aim the cursor toward the arc start and enter a positive radius.");
          return pick(add(a,scale(direction,radius)));
        }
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
      if(s.mode==="centerCircle"){
        const toggle=/^diameter(?:\s*=\s*(yes|no))?$/i.exec(text);
        if(a&&toggle)return update({circleMeasure:(toggle[1]?toggle[1].toLowerCase()==="yes":s.circleMeasure!=="Diameter")?"Diameter":"Radius"});
        const named=/^(radius|diameter|circumference|area)(?:\s*=\s*(.+))?$/i.exec(text);
        const measure=named?circleMeasures[named[1].toLowerCase() as keyof typeof circleMeasures]:s.circleMeasure??"Radius";
        if(named&&!named[2])return update({circleMeasure:measure});
        if(a){
          const radius=circleRadius(named?named[2]:text,measure,context.units);
          if(radius===undefined||radius<=TOL||!Number.isFinite(radius))return error(`Enter a positive finite ${measure.toLowerCase()}.`);
          if(!s.vertical)return apply(shape(a,x,n,radius));
          const circle=input.cursor&&verticalCircle(a,input.cursor,n,radius);
          return circle?apply(circle):error("Aim to the side of the CPlane normal to orient the circle.");
        }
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
  function pick(point:Pt,aim?:Pt){
    const [a]=s.points,num=s.points.length;
    if(!finite(point))return error("Pick a finite point.");
    const p=planar&&a&&!(s.mode==="radiusArc"&&num===1)?add(a,radial(sub(point,a),n)):point;
    if(s.points.some(q=>norm(sub(p,q))<=TOL))return error("Pick a different point.");
    if(!num)return update({points:[p]});
    const needsThird=s.mode!=="centerCircle"&&s.mode!=="diameter";
    if(num===1&&needsThird)return update({points:[a,p]});
    const candidate=geometry(s,p,n,x,aim);
    return !candidate&&s.vertical?error("Aim to the side of the CPlane normal to orient the circle."):apply(candidate);
  }
  const plane={...context.plane,origin:planar&&s.points[0]?s.points[0]:context.plane.origin};
  return {prompt:prompt(s),points:s.points,options:options(s),plane,planePolicy:planar?"plane":"free",step,
    rebaseEmpty:next=>onPlaneDraft(next,s)!,
    preview:p=>renderPreview(s,planar&&s.points[0]?add(s.points[0],radial(sub(p,s.points[0]),n)):p,n,x,context.units)};
}
function onPlaneDraft(context:Context,state:State):Draft|undefined{
  const {xAxis,yAxis,origin}=context.plane;
  const x=unit(xAxis),n=unit(crossPt(xAxis,yAxis));
  if(x&&n&&finite(origin))return build(context,state,n,x);
}
const arcModes:Readonly<Record<string,Mode>>={
  center:"centerArc", startpoint:"startArc", "startpoint throughpoint":"throughArc", "startpoint direction":"directionArc",
  "startpoint enddirection":"endDirectionArc", "startpoint radius":"radiusArc",
};
function definition(mode:Mode,kind:"Circle"|"Arc"):ExactPointDefinitionV2{
  return {start(raw,context){
    const tokens=raw.trim().toLowerCase().split(/\s+/).filter(Boolean).map(t=>t.replace(/^_/,"")).join(" ");
    const vertical=kind==="Circle"&&mode==="centerCircle"&&verticalCircleOption.exec(tokens);
    let state:State={mode,points:[],clockwise:false};
    if(tokens){
      if(kind==="Circle"&&mode==="centerCircle"&&["diameter","2point","3point"].includes(tokens))
        state={...state,mode:tokens==="3point"?"circle3":"diameter"};
      else if(vertical)state={...state,vertical:vertical[1]!=="no"};
      else if(kind==="Circle"&&mode==="centerCircle"&&(tokens==="circumference"||tokens==="area"))
        state={...state,circleMeasure:circleMeasures[tokens]};
      else if(kind==="Arc"&&Object.prototype.hasOwnProperty.call(arcModes,tokens))
        state={...state,mode:arcModes[tokens]};
      else if(kind==="Arc"&&/^direction\s*=\s*(cw|ccw)$/.test(tokens))
        state={...state,clockwise:/=\s*cw$/.test(tokens)};
      else return;
    }
    return onPlaneDraft(context,state);
  }};
}
export const conicExactPointCommandsV2:Readonly<Record<string,ExactPointDefinitionV2>>={
  Circle:definition("centerCircle","Circle"),
  CircleDiameter:definition("diameter","Circle"),
  Circle3Pt:definition("circle3","Circle"),
  Arc:definition("centerArc","Arc"),
  ArcCenter:definition("centerArc","Arc"),
};
