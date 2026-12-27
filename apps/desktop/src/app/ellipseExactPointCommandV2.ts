import {formatMeasurement,parseModelLength} from "../core/measurement";
import type {InteractivePreview} from "../types/blueprint";
import {crossPt,dotPt} from "../viewport/cplane";
import type {ExactPointDefinitionV2,ExactPointDraftV2,ExactPointStepV2} from "./exactPointCommandV2";
import type {ExactEllipsePreparationV2} from "./exactSurfacePickToolV2";
import {typedExactInputPointV2} from "./pathExactPointCommandsV2";
import type {Pt} from "./types";

type Axis={direction:Pt;radius:number};
type Context=Parameters<ExactPointDefinitionV2["start"]>[1];
type Variant="diameter"|"corner"|"fromfoci";
type Ellipse={center:Pt;x:Pt;y:Pt;radiusX:number;radiusY:number};
const TOL=1e-9;
const xyz=([x,y,z]:Pt)=>({x,y,z});
const add=(a:Pt,b:Pt):Pt=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const sub=(a:Pt,b:Pt):Pt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const scale=(p:Pt,s:number):Pt=>[p[0]*s,p[1]*s,p[2]*s];
const validRadius=(r:number)=>Number.isFinite(r)&&r>TOL;
const unit=(p:Pt,len=Math.hypot(...p)):Pt|undefined=>validRadius(len)?scale(p,1/len):undefined;
const error=(message:string)=>({error:message});
const variantOptions={Diameter:"",Corner:"",FromFoci:""};
const variant=(raw:string):Variant|undefined=>{
  const mode=raw.trim().replace(/^_/,"").toLowerCase();
  if(mode==="diameter"||mode==="corner"||mode==="fromfoci")return mode;
};

function request(e:Ellipse,bodyId:string):ExactEllipsePreparationV2{
  const {center,x,y,radiusX,radiusY}=e;
  return {type:"ellipse",bodyId,frame:{origin:xyz(center),x_axis:xyz(x),y_axis:xyz(y),normal:xyz(crossPt(x,y))},radiusX,radiusY};
}
function ghost(e:Ellipse,preview:InteractivePreview,anchor:Pt,units:Context["units"]):InteractivePreview{
  const {center,x,y,radiusX,radiusY}=e,steps=64;
  const sampled=Array.from({length:steps},(_,i)=>{
    const angle=i*2*Math.PI/steps;
    return xyz(add(center,add(scale(x,radiusX*Math.cos(angle)),scale(y,radiusY*Math.sin(angle)))));
  });
  return {...preview,curves:[{kind:"Nurbs",points:sampled,closed:true}],
    dimensionLabel:`${formatMeasurement(radiusX,1,units)} × ${formatMeasurement(radiusY,1,units)}`,dimensionAnchor:anchor};
}

function variantDraft(context:Context,mode:Variant,n:Pt,x:Pt,points:Pt[]=[],spatialDiameter=false):ExactPointDraftV2{
  const [a,b]=points,planeY=crossPt(n,x);
  const planar=(d:Pt)=>sub(d,scale(n,dotPt(d,n)));
  const prompt=mode==="corner"?(a?"Opposite corner of ellipse:":"First corner of ellipse:"):
    mode==="diameter"?(b?"End of second axis, or enter its length:":a?"End of diameter, or enter its length:":"Start of diameter:"):
    b?"Point on ellipse:":a?"Second focus of ellipse:":"First focus of ellipse:";
  const next=(p:Pt[],spatial=false)=>variantDraft(context,mode,n,x,p,spatial);
  const chord=a&&b&&sub(b,a),length=chord?Math.hypot(...chord):0;
  const axis=chord&&unit(chord,length),center=a&&chord&&add(a,scale(chord,.5));
  const acrossDiameter=(d:Pt)=>sub(d,scale(axis!,dotPt(d,axis!)));
  const second=axis&&(unit(crossPt(n,axis))??unit(acrossDiameter(planeY)));
  function fromDiameter(radiusY:number,y=second):Ellipse|undefined{
    if(center&&axis&&y&&validRadius(radiusY))return {center,x:axis,y,radiusX:length/2,radiusY};
  }
  function fit(point:Pt):Ellipse|undefined{
    if(!a)return;
    const relative=sub(point,a);
    if(mode==="corner"){
      const dx=dotPt(relative,x)/2,dy=dotPt(relative,planeY)/2;
      if(!validRadius(Math.abs(dx))||!validRadius(Math.abs(dy)))return;
      return {center:add(a,add(scale(x,dx),scale(planeY,dy))),x,y:planeY,radiusX:Math.abs(dx),radiusY:Math.abs(dy)};
    }
    if(!axis||!center)return;
    if(mode==="diameter"){
      if(spatialDiameter){
        const minor=acrossDiameter(relative),radius=Math.hypot(...minor);
        return fromDiameter(radius,unit(minor,radius));
      }
      return second&&fromDiameter(Math.abs(dotPt(sub(point,center),second)));
    }
    const longitudinal=dotPt(relative,axis),perpendicular=sub(relative,scale(axis,longitudinal));
    const height=Math.hypot(...perpendicular),y=unit(perpendicular,height);
    if(!y)return;
    const d1=Math.hypot(longitudinal,height),d2=Math.hypot(longitudinal-length,height);
    const major=d1/2+d2/2,c=length/2;
    // Difference of hypot and its axial leg, without losing thin ellipses
    // when the semimajor and focal distance round to the same number.
    const gap=Math.max(0,-longitudinal,longitudinal-length)+
      height/2*(height/(d1+Math.abs(longitudinal))+height/(d2+Math.abs(longitudinal-length)));
    const minor=Math.sqrt(gap)*Math.sqrt(major+c);
    if(validRadius(major)&&validRadius(minor))return {center,x:axis,y,radiusX:major,radiusY:minor};
  }
  function finish(ellipse:Ellipse|undefined):ExactPointStepV2{
    return ellipse?{prepareRequest:request(ellipse,context.id)}:error(mode==="corner"?"Pick an opposite corner with nonzero width and height.":
      mode==="fromfoci"?"Pick a point off the line through the two foci.":"Choose a nonzero second axis.");
  }
  function pick(point:Pt,world=false):ExactPointStepV2{
    if(!point.every(Number.isFinite))return error(prompt);
    if(!a)return next([point]);
    if(!b&&mode!=="corner"){
      const onCPlane=mode==="diameter"&&!world;
      const delta=onCPlane?planar(sub(point,a)):sub(point,a);
      const distance=Math.hypot(...delta);
      if(!validRadius(mode==="diameter"?distance/2:distance))return error("Pick a different point.");
      return next([a,onCPlane?add(a,delta):point],mode==="diameter"&&world&&Math.abs(dotPt(delta,n))>TOL);
    }
    return finish(fit(point));
  }
  const acceptedPreview=():InteractivePreview|null=>a?{curves:[],meshes:[],markers:points,
    guideLines:b?[{from:a,to:b,dashed:true}]:[]}:null;
  return {prompt,points,planePolicy:mode==="fromfoci"||spatialDiameter?"free":"plane",options:a?{Undo:""}:variantOptions,acceptedPreview,
    step(input){
      if(input.kind==="finish")return error(prompt);
      if(input.kind==="point")return pick(input.point);
      const text=input.text.trim().replace(/^_/,"");
      if(/^(u|undo)$/i.test(text))return a?next(points.slice(0,-1)):error("No point to undo.");
      if(!a){const other=variant(text);if(other)return variantDraft(context,other,n,x);}
      const point=typedExactInputPointV2(text,context,b??a);
      if(point)return pick(point,/^w/i.test(text));
      if(!a||mode!=="diameter")return error(prompt);
      const value=parseModelLength(text,context.units);
      if(value===null||!(value>0))return error("Enter a positive axis length or pick its endpoint.");
      if(b)return finish(fromDiameter(value,spatialDiameter&&input.cursor?unit(acrossDiameter(sub(input.cursor,a))):second));
      const direction=(input.cursor&&unit(planar(sub(input.cursor,a))))??x;
      return pick(add(a,scale(direction,value)));
    },
    preview(point){
      const accepted=acceptedPreview();
      if(!a||!accepted)return {curves:[],meshes:[],markers:[point],guideLines:[]};
      const ellipse=fit(point),tip=mode==="diameter"&&!b?add(a,planar(sub(point,a))):
        spatialDiameter&&ellipse?add(ellipse.center,scale(ellipse.y,ellipse.radiusY)):point;
      accepted.guideLines.push({from:mode==="diameter"&&center?center:a,to:tip,dashed:true});
      if(ellipse)return ghost(ellipse,accepted,tip,context.units);
      return mode==="diameter"&&!b?{...accepted,dimensionLabel:formatMeasurement(Math.hypot(...sub(tip,a)),1,context.units),dimensionAnchor:tip}:accepted;
    },
  };
}

/** The viewport only owns guides and a sampled ghost; Rust builds the rational curve. */
export const ellipseExactPointCommandV2:ExactPointDefinitionV2={
  start(raw,context){
    const mode=variant(raw);
    if(raw.trim()&&!mode)return;
    const normal=unit(crossPt(context.plane.xAxis,context.plane.yAxis));
    const planeX=unit(context.plane.xAxis);
    if(!normal||!planeX)return;
    const planeNormal=normal,defaultDirection=planeX;
    const label=(length:number)=>formatMeasurement(length,1,context.units);
    function draft(center?:Pt,first?:Axis):ExactPointDraftV2{
      const endpoint=center&&first&&add(center,scale(first.direction,first.radius));
      const points=center?(endpoint?[center,endpoint]:[center]):[];
      const y=first&&unit(crossPt(planeNormal,first.direction));
      const prompt=!center?"Center of ellipse:":
        first?"End of second axis, or enter its length:":"End of first axis, or enter its length:";
      function firstAxis(origin:Pt,point:Pt):Axis|undefined{
        const d=sub(point,origin),planar=sub(d,scale(planeNormal,dotPt(d,planeNormal)));
        const radius=Math.hypot(...planar),direction=unit(planar,radius);
        return direction&&{direction,radius};
      }
      function finish(axis2:number):ExactPointStepV2{
        if(!center||!first||!y||!validRadius(axis2))return error("Choose a nonzero second axis.");
        return {prepareRequest:request({center,x:first.direction,y,radiusX:first.radius,radiusY:axis2},context.id)};
      }
      function pick(point:Pt):ExactPointStepV2{
        if(!point.every(Number.isFinite))return error(prompt);
        if(!center)return draft(point);
        if(y)return finish(Math.abs(dotPt(sub(point,center),y)));
        const axis=firstAxis(center,point);
        return axis?draft(center,axis):error("Choose a nonzero first axis.");
      }
      function acceptedPreview():InteractivePreview|null{
        if(!center)return null;
        return {curves:[],meshes:[],markers:points,
          guideLines:endpoint?[{from:center,to:endpoint,dashed:true}]:[]};
      }
      return {
        prompt,points,planePolicy:"plane",options:center?{Undo:""}:variantOptions,
        step(input){
          if(input.kind==="finish")return error(prompt);
          if(input.kind==="point")return pick(input.point);
          const text=input.text.trim().replace(/^_/,"");
          if(/^(u|undo)$/i.test(text))return first?draft(center):center?draft():error("No point to undo.");
          if(!center){const other=variant(text);if(other)return variantDraft(context,other,planeNormal,defaultDirection);}
          const point=typedExactInputPointV2(text,context,endpoint??center);
          if(point)return pick(point);
          if(!center)return error(prompt);
          const radius=parseModelLength(text,context.units);
          if(radius===null||!validRadius(radius))return error("Enter a positive axis length or pick its endpoint.");
          if(first)return finish(radius);
          const direction=(input.cursor&&firstAxis(center,input.cursor)?.direction)??defaultDirection;
          return draft(center,{direction,radius});
        },
        acceptedPreview,
        preview(point){
          if(!center)return {curves:[],meshes:[],markers:[point],guideLines:[]};
          if(!first||!endpoint||!y){
            const axis=firstAxis(center,point);
            if(!axis)return acceptedPreview();
            const end=add(center,scale(axis.direction,axis.radius));
            return {curves:[],meshes:[],markers:points,guideLines:[{from:center,to:end,dashed:true}],
              dimensionLabel:label(axis.radius),dimensionAnchor:end};
          }
          const signed=dotPt(sub(point,center),y),radius=Math.abs(signed);
          if(!validRadius(radius))return acceptedPreview();
          const end=add(center,scale(y,signed)),accepted=acceptedPreview()!;
          accepted.guideLines.push({from:center,to:end,dashed:true});
          return ghost({center,x:first.direction,y,radiusX:first.radius,radiusY:radius},accepted,end,context.units);
        },
      };
    }
    return mode?variantDraft(context,mode,planeNormal,defaultDirection):draft();
  },
};
