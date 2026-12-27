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
type Mode="centerCircle"|"diameter"|"circle3"|"fitPoints"|"deformable"|"centerArc"|"startArc"|"throughArc"|"directionArc"|"endDirectionArc"|"radiusArc";
type CircleMeasure="Radius"|"Diameter"|"Circumference"|"Area";
type State={mode:Mode; points:Pt[]; clockwise:boolean; radius?:number; circleMeasure?:CircleMeasure;vertical?:boolean;pointCount?:number};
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
function verticalDiameterCircle(p1:Pt,p2:Pt,up:Pt,frameX:Pt,aim?:Pt):Shape|undefined{
  const delta=sub(p2,p1),radius=norm(delta)/2;
  if(!(radius>TOL&&Number.isFinite(radius)))return;
  const center=add(p1,scale(delta,.5));
  const heading=unit(radial(delta,up))??(aim&&unit(radial(sub(aim,p1),up)))??unit(frameX);
  return heading&&shape(center,delta,crossPt(heading,up),radius);
}
/** Jacobi eigendecomposition for a symmetric 3x3 matrix. Returns eigenvalues ascending with orthonormal columns. */
export function eigenSymmetric3x3(m:readonly [readonly [number,number,number],readonly [number,number,number],readonly [number,number,number]]):{values:[number,number,number];vectors:[Pt,Pt,Pt]}{
  const a=[m[0].slice(),m[1].slice(),m[2].slice()];
  const v:number[][]=[[1,0,0],[0,1,0],[0,0,1]];
  for(let iter=0;iter<32;iter++){
    let p=0,q=1,max=Math.abs(a[0]![1]!);
    if(Math.abs(a[0]![2]!)>max){p=0;q=2;max=Math.abs(a[0]![2]!);}
    if(Math.abs(a[1]![2]!)>max){p=1;q=2;max=Math.abs(a[1]![2]!);}
    if(max<1e-15)break;
    const app=a[p]![p]!,aqq=a[q]![q]!,apq=a[p]![q]!;
    const tau=(aqq-app)/(2*apq);
    const t=(tau>=0?1:-1)/(Math.abs(tau)+Math.sqrt(1+tau*tau));
    const c=1/Math.sqrt(1+t*t),s=t*c;
    a[p]![p]=app-t*apq;a[q]![q]=aqq+t*apq;a[p]![q]=0;a[q]![p]=0;
    for(let r=0;r<3;r++){
      if(r!==p&&r!==q){
        const arp=a[r]![p]!,arq=a[r]![q]!;
        a[r]![p]=c*arp-s*arq;a[p]![r]=a[r]![p]!;
        a[r]![q]=s*arp+c*arq;a[q]![r]=a[r]![q]!;
      }
      const vrp=v[r]![p]!,vrq=v[r]![q]!;
      v[r]![p]=c*vrp-s*vrq;v[r]![q]=s*vrp+c*vrq;
    }
  }
  const order=[0,1,2].sort((i,j)=>a[i]![i]!-a[j]![j]!);
  return {
    values:order.map(i=>a[i]![i]!) as [number,number,number],
    vectors:order.map(i=>[v[0]![i]!,v[1]![i]!,v[2]![i]!] as Pt) as [Pt,Pt,Pt],
  };
}
function fitCirclePoints(points:readonly Pt[]):Shape|undefined{
  if(points.length<3||!points.every(finite))return;
  if(points.length===3){
    const [a,b,c]=points;
    const local=circleThrough(sub(b,a),sub(c,a));
    return local&&{...local,center:add(a,local.center)};
  }
  const n=points.length;
  let mx=0,my=0,mz=0;
  for(const p of points){mx+=p[0];my+=p[1];mz+=p[2];}
  const centroid:Pt=[mx/n,my/n,mz/n];
  const qs=points.map(p=>sub(p,centroid));
  const cov:[[number,number,number],[number,number,number],[number,number,number]]=[[0,0,0],[0,0,0],[0,0,0]];
  for(const q of qs){
    for(let r=0;r<3;r++)for(let c=0;c<3;c++)cov[r]![c]+=q[r]!*q[c]!;
  }
  const {vectors}=eigenSymmetric3x3(cov);
  const normal=unit(vectors[0]),u=unit(vectors[2]),v=normal&&u&&unit(crossPt(normal,u));
  if(!normal||!u||!v)return;
  let sxx=0,syy=0,sxy=0,sxxx=0,syyy=0,sxyy=0,sxxy=0;
  for(const q of qs){
    const x=dotPt(q,u),y=dotPt(q,v),x2=x*x,y2=y*y;
    sxx+=x2;syy+=y2;sxy+=x*y;
    sxxx+=x2*x;syyy+=y2*y;sxyy+=x*y2;sxxy+=x2*y;
  }
  const det=sxx*syy-sxy*sxy;
  if(!Number.isFinite(det)||Math.abs(det)<=1e-18)return;
  const rhsX=sxxx+sxyy,rhsY=sxxy+syyy;
  const cx=(syy*rhsX-sxy*rhsY)/(2*det);
  const cy=(sxx*rhsY-sxy*rhsX)/(2*det);
  const r2=cx*cx+cy*cy+(sxx+syy)/n;
  if(!(r2>TOL*TOL&&Number.isFinite(r2)))return;
  const center=add(centroid,add(scale(u,cx),scale(v,cy)));
  return shape(center,u,normal,Math.sqrt(r2));
}
/** Insert knot t once into a clamped or unclamped B-spline curve of given degree. */
function insertKnot(degree:number,knots:number[],pts:Pt[],t:number):{knots:number[];pts:Pt[]}{
  let k=-1;
  for(let i=0;i<knots.length-1;i++){
    if(knots[i]!<=t&&t<knots[i+1]!){k=i;break;}
  }
  if(k<0)return {knots,pts};
  const newKnots=[...knots.slice(0,k+1),t,...knots.slice(k+1)];
  const newPts:Pt[]=[];
  for(let i=0;i<=pts.length;i++){
    if(i<=k-degree)newPts.push(pts[i]!);
    else if(i>k)newPts.push(pts[i-1]!);
    else{
      const denom=knots[i+degree]!-knots[i]!;
      const alpha=denom>0?(t-knots[i]!)/denom:0;
      const prev=pts[i-1]!,curr=pts[i]!;
      newPts.push([
        (1-alpha)*prev[0]+alpha*curr[0],
        (1-alpha)*prev[1]+alpha*curr[1],
        (1-alpha)*prev[2]+alpha*curr[2],
      ]);
    }
  }
  return {knots:newKnots,pts:newPts};
}
/**
 * Build an exact closed clamped degree-3 NURBS curve approximating an ellipse/circle
 * with N=pointCount uniform periodic control points, converted cleanly via Boehm knot
 * insertion so all interior knots have multiplicity 1 (< degree+1) and endpoints match exactly.
 */
export function buildDeformableConicCurve(
  id:string,center:Pt,xAxis:Pt,yAxis:Pt,radiusX:number,radiusY:number,pointCount=12,
):ExactCurveCommandV2{
  const N=Math.max(4,Math.min(1024,Math.round(pointCount)));
  const scaleFactor=3/(2+Math.cos(TAU/N));
  const rx=radiusX*scaleFactor,ry=radiusY*scaleFactor;
  const ring:Pt[]=Array.from({length:N},(_,i)=>{
    const a=i*TAU/N;
    return add(center,add(scale(xAxis,rx*Math.cos(a)),scale(yAxis,ry*Math.sin(a))));
  });
  // Wrap periodic control points (N+4 points) and unclamped uniform knots over [-3..N+4]
  // so both t=0 and t=N lie strictly inside the active domain for Boehm knot insertion.
  let pts:Pt[]=[ring[N-1]!,...ring,ring[0]!,ring[1]!,ring[2]!];
  let knots:number[]=Array.from({length:pts.length+4},(_,i)=>i-3);
  // Insert knot 0 three times and knot N three times to clamp ends exactly.
  for(let j=0;j<3;j++)({knots,pts}=insertKnot(3,knots,pts,0));
  for(let j=0;j<3;j++)({knots,pts}=insertKnot(3,knots,pts,N));
  // Trim to the clamped domain [0, N]: knots from first 0 through last N.
  const start=knots.indexOf(0);
  const clampedKnots=knots.slice(start,start+N+7);
  const clampedPts=pts.slice(start,start+N+3);
  // Ensure exact bitwise equality at clamped ends for closed curve consumers.
  const endKnot=clampedKnots[clampedKnots.length-1]!;
  clampedKnots[0]=0;clampedKnots[1]=0;clampedKnots[2]=0;clampedKnots[3]=0;
  clampedKnots[clampedKnots.length-4]=endKnot;clampedKnots[clampedKnots.length-3]=endKnot;
  clampedKnots[clampedKnots.length-2]=endKnot;clampedKnots[clampedKnots.length-1]=endKnot;
  const avgStart=scale(add(clampedPts[0]!,clampedPts[clampedPts.length-1]!),0.5);
  clampedPts[0]=avgStart;clampedPts[clampedPts.length-1]=avgStart;
  return {
    type:"nurbs_curve",
    id,
    degree:3,
    knots:clampedKnots,
    controls:clampedPts.map(([x,y,z])=>[x,y,z,1]),
    closed:true,
  };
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
const pointCountOption=/^(?:pointcount|points)\s*=\s*(\d{1,4})$/i;
function parsePointCount(text:string):number|undefined{
  const n=Number(text);
  return Number.isInteger(n)&&n>=4&&n<=1024?n:undefined;
}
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
      s.vertical?"Center of vertical circle:":"Center of circle (Vertical/2Point/3Point/FitPoints/Deformable/Circumference/Area):";
    case "diameter":return num?(s.vertical?"End of vertical diameter (pick point or type a length along cursor):":"End of diameter (pick point or type a length along cursor):"):
      (s.vertical?"Start of vertical diameter:":"Start of diameter:");
    case "circle3":return ["First point on circle:","Second point on circle:","Third point on circle:"][num];
    case "fitPoints":return num<3?`Pick point ${num+1} to fit circle (${num} picked, at least 3):`:
      `Pick more points or press Enter to fit circle (${num} picked):`;
    case "deformable":return num?`${s.circleMeasure??"Radius"} of deformable circle (PointCount=${s.pointCount??12}):`:
      `Center of deformable circle (PointCount=${s.pointCount??12}):`;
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
      if(s.vertical)return a&&verticalDiameterCircle(a,p,n,frameX,aim);
      const d=a&&radial(sub(p,a),n);
      return d&&shape(add(a,scale(d,.5)),frameX,n,norm(d)/2);
    }
    case "circle3":{
      const local=a&&b&&circleThrough(sub(b,a),sub(p,a));
      return local&&{...local,center:add(a,local.center)};
    }
    case "fitPoints":return s.points.length>=2?fitCirclePoints([...s.points,p]):undefined;
    case "deformable":{
      const d=a&&radial(sub(p,a),n);return d&&shape(a,frameX,n,norm(d));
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
      {Vertical:s.vertical?"Yes":"No",Diameter:"",...(!s.vertical?{"2Point":"","3Point":"",FitPoints:"",Deformable:""}:{}),Circumference:"",Area:""};
    case "diameter":return s.points.length?undo:{Vertical:s.vertical?"Yes":"No"};
    case "fitPoints":return undo;
    case "deformable":return {PointCount:String(s.pointCount??12),...undo};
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
  const planar=["centerCircle","diameter","deformable","centerArc","radiusArc"].includes(s.mode)&&
    !s.vertical&&!(s.mode==="radiusArc"&&start&&end&&!onPlane(sub(end,start),n));
  const error=(message:string)=>({error:message});
  const update=(more:Partial<State>)=>build(context,{...s,...more},n,x);
  const apply=(g:Shape|undefined)=>{
    if(!g)return error("Pick distinct points that define a valid circle or arc.");
    if(s.mode==="deformable"){
      const command=buildDeformableConicCurve(context.id,g.center,g.x,g.y,g.radius,g.radius,s.pointCount??12);
      return {command};
    }
    const command=toCommand(g,context.id);
    return command?{command}:error("Pick distinct points that define a valid circle or arc.");
  };
  function step(input:Input){
    const [a,b]=s.points,num=s.points.length;
    if(input.kind==="finish"){
      if(s.mode==="fitPoints"&&num>=3)return apply(fitCirclePoints(s.points));
      return error(prompt(s));
    }
    if(input.kind==="text"){
      const text=input.text.trim().replace(/^_/,"");
      if(num&&/^(?:u|undo)$/i.test(text))return update({points:s.points.slice(0,-1),radius:undefined});
      if(!num&&s.mode==="centerCircle"){
        const vertical=verticalCircleOption.exec(text);
        if(vertical)return update({vertical:vertical[1]?vertical[1].toLowerCase()==="yes":!s.vertical});
        if(/^(?:diameter|2point)$/i.test(text))return update({mode:"diameter"});
        if(!s.vertical&&/^3point$/i.test(text))return update({mode:"circle3"});
        if(!s.vertical&&/^fitpoints$/i.test(text))return update({mode:"fitPoints"});
        if(!s.vertical&&/^deformable$/i.test(text))return update({mode:"deformable",pointCount:s.pointCount??12});
      }
      if(!num&&s.mode==="diameter"){
        const vertical=verticalCircleOption.exec(text);
        if(vertical)return update({vertical:vertical[1]?vertical[1].toLowerCase()==="yes":!s.vertical});
      }
      if(s.mode==="deformable"){
        const pc=pointCountOption.exec(text);
        if(pc){
          const count=parsePointCount(pc[1]!);
          return count?update({pointCount:count}):error("PointCount must be an integer between 4 and 1024.");
        }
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
      if(s.mode==="centerCircle"||s.mode==="deformable"){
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
        const cursor=input.cursor;
        if(s.vertical){
          const dir=cursor&&unit(sub(cursor,a));
          if(d===null||d<=TOL||!dir)return error("Aim the cursor in the vertical diameter direction and enter a positive length.");
          return apply(verticalDiameterCircle(a,add(a,scale(dir,d)),n,x,cursor));
        }
        const v=cursor&&radial(sub(cursor,a),n), direction=v&&unit(v);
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
    if(s.mode==="fitPoints")return update({points:[...s.points,p]});
    if(!num)return update({points:[p]});
    const needsThird=s.mode!=="centerCircle"&&s.mode!=="diameter"&&s.mode!=="deformable";
    if(num===1&&needsThird)return update({points:[a,p]});
    const candidate=geometry(s,p,n,x,aim);
    return !candidate&&s.vertical?error("Aim to the side of the CPlane normal to orient the circle."):apply(candidate);
  }
  const plane={...context.plane,origin:planar&&s.points[0]?s.points[0]:context.plane.origin};
  return {prompt:prompt(s),points:s.points,options:options(s),plane,planePolicy:planar?"plane":"free",step,
    canFinish:s.mode==="fitPoints"&&s.points.length>=3,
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
    const parts=raw.trim().toLowerCase().split(/\s+/).filter(Boolean).map(t=>t.replace(/^_/,""));
    const tokens=parts.join(" ");
    let state:State={mode,points:[],clockwise:false};
    if(tokens){
      if(kind==="Circle"&&mode==="centerCircle"){
        let hasVertical=false,hasDiameter=false,has3Pt=false,hasFit=false,hasDeformable=false;
        let pointCount:number|undefined;
        let measure:CircleMeasure|undefined;
        let recognized=true;
        for(const part of parts){
          const v=verticalCircleOption.exec(part);
          const pc=pointCountOption.exec(part);
          if(v){hasVertical=v[1]!=="no";}
          else if(part==="diameter"||part==="2point"){hasDiameter=true;}
          else if(part==="3point"){has3Pt=true;}
          else if(part==="fitpoints"){hasFit=true;}
          else if(part==="deformable"){hasDeformable=true;}
          else if(pc){
            const n=parsePointCount(pc[1]!);
            if(!n){recognized=false;break;}
            pointCount=n;
          }
          else if(part==="circumference"||part==="area"){measure=circleMeasures[part];}
          else{recognized=false;break;}
        }
        if(!recognized)return;
        if(hasVertical&&hasDiameter)state={...state,mode:"diameter",vertical:true};
        else if(hasFit)state={...state,mode:"fitPoints"};
        else if(hasDeformable)state={...state,mode:"deformable",pointCount:pointCount??12};
        else if(hasDiameter)state={...state,mode:"diameter"};
        else if(has3Pt)state={...state,mode:"circle3"};
        else if(hasVertical)state={...state,vertical:true,circleMeasure:measure};
        else if(measure)state={...state,circleMeasure:measure};
        else if(pointCount!==undefined)return;
      }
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
