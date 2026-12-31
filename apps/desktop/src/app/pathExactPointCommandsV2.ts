import { cplanePointToWorld, cplaneZAxis } from "../viewport/cplane";
import { formatMeasurement, parseModelLength } from "../core/measurement";
import type { InteractivePreview } from "../types/blueprint";
import type { ExactPointDefinitionV2 } from "./exactPointCommandV2";
import type { ExactInterpolationOptionsV2, ExactPointCurvePreparationV2 } from "./exactSurfacePickToolV2";
import { hasInterpCurveOptionsV2, interpCurveLabelsV2, readInterpCurveOptionV2 } from "./interpCurveOptionsV2";
import type { Pt } from "./types";
import {createPointCurveGhostV2,withoutCurveSeamV2} from "./exactCurveGhostV2";

type Name = "Polyline" | "Curve" | "InterpCrv";
type Context = Parameters<ExactPointDefinitionV2["start"]>[1];
type Draft = NonNullable<ReturnType<ExactPointDefinitionV2["start"]>>&{hover?(point:Pt,repaint:()=>void):void;hoverInvalid?():void;acceptedPreview?():InteractivePreview|null};
const EPS = 1e-9;
const CURVE_LIMIT = 64;
const POLYLINE_LIMIT = 4096;
const xyz = ([x,y,z]: Pt) => ({x,y,z});
const between = (a: Pt,b: Pt) => Math.hypot(a[0]-b[0],a[1]-b[1],a[2]-b[2]);
const plus = (a: Pt,b: Pt): Pt => [a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const scale = (a: Pt,value: number): Pt => [a[0]*value,a[1]*value,a[2]*value];
const minus = (a: Pt,b: Pt): Pt => [a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const finite = (p: Pt) => p.every(Number.isFinite);

export function typedExactInputPointV2(raw: string, context: Context, previous?: Pt): Pt | undefined {
  const match = /^([rw])?\s*(.+)$/i.exec(raw);
  if (!match) return;
  const [ , prefix, coordinates] = match;
  const parts = coordinates.split(",");
  if (parts.length !== 2 && parts.length !== 3) return;
  const values = parts.map(part => parseModelLength(part,context.units));
  const [x,y,z=0] = values;
  if (x===null || y===null || z===null) return;
  if (prefix?.toLowerCase()==="w") return [x,y,z];
  const cp=context.plane;
  const point=plus(cplanePointToWorld(cp,x,y),scale(cplaneZAxis(cp),z));
  if (prefix?.toLowerCase()==="r") return previous && plus(previous,minus(point,cp.origin));
  return point;
}

const family=(name:Name):ExactPointDefinitionV2=>({
  start(raw,context) {
    const limit=name==="Polyline"?POLYLINE_LIMIT:CURVE_LIMIT;
    const rawOptions=raw.trim().replace(/^_/,"");
    const initialClose=/(?:^|\s)_?(?:p|persistentclose)(?:\s*=\s*(yes|no))?(?=$|\s)/i.exec(rawOptions);
    const argument=initialClose?(rawOptions.slice(0,initialClose.index)+rawOptions.slice(initialClose.index+initialClose[0].length)).trim().replace(/^_/,""):rawOptions;
    const degreeValue=(value:string)=>/^_?degree\s*=\s*(\d+)$/i.exec(value)?.[1];
    const allowedDegree=(value:number)=>Number.isInteger(value) && value>=1 && value<=11 && (name!=="InterpCrv"||value===3);
    const closed=!!initialClose&&initialClose[1]?.toLowerCase()!=="no";
    let initialDegree=degreeValue(argument), fit:ExactInterpolationOptionsV2={};
    if(name==="InterpCrv"&&argument) {
      for(const token of argument.split(/\s+(?=_?(?:degree|knots|knotstyle|starttangent|endtangent)\s*=)/i)){
        const degree=degreeValue(token);
        if(degree!==undefined){if(!allowedDegree(Number(degree)))return;initialDegree=degree;continue;}
        const option=readInterpCurveOptionV2(token,fit,context);
        if(!option)return;
        fit=option;
      }
    }else if(argument && !(name==="Polyline" && /^mode\s*=\s*line$/i.test(argument)) &&
        !(name!=="Polyline" && initialDegree!==undefined && allowedDegree(Number(initialDegree))))return;
    if(closed&&hasInterpCurveOptionsV2(fit))return;

    const closedFitMessage="InterpCrv: set Knots=Default and tangents=None to use Close.";
    const make=(points:Pt[],degree?:number,persistentClose=false,interpolation:ExactInterpolationOptionsV2={}):Draft=>{
      const prior=points[points.length-1];
      const closedMinimum=name==="InterpCrv"?4:name==="Polyline"?3:2;
      const canFinish=persistentClose?withoutCurveSeamV2(points).length>=closedMinimum:points.length>=2;
      const closingGuide=(last:Pt,count:number):InteractivePreview["guideLines"]=>
        name==="Polyline"&&persistentClose&&count>=3&&between(last,points[0])>EPS?
          [{from:last,to:points[0],dashed:true}]:[];
      const ghost=name==="Polyline"?undefined:createPointCurveGhostV2(points,name==="Curve"?"controls":"interpolate",degree,{closed:persistentClose,interpolation});
      const kind=name==="Curve"?"control point":name==="InterpCrv"?"point to interpolate":"polyline vertex";
      function add(point:Pt) {
        if (!finite(point) || (prior && (!Number.isFinite(between(prior,point)) || between(prior,point)<=EPS)))
          return {error:name+": pick a distinct finite point."};
        if (name==="Polyline" && points.length && between(points[0],point)<=EPS) {
          if (points.length>=3 && points.some(p=>between(points[0],p)>EPS && between(prior,p)>EPS))
            return finish(true);
          return {error:name+": pick at least three distinct vertices before closing."};
        }
        if (points.length===limit) return {error:name+": "+limit+" points maximum. Finish with Enter or undo a point."};
        return make([...points,[...point]],degree,persistentClose,interpolation);
      }
      function finish(closed:boolean) {
        if(closed&&hasInterpCurveOptionsV2(interpolation))return {error:closedFitMessage};
        const minimum=closed?closedMinimum:2;
        if (points.length<minimum) return {error:name+": pick at least "+minimum+" points."};
        if (!closed && between(points[0],prior)<=EPS)
          return {error:name+": use Close for coincident start and end points, or Undo the last point."};
        const unique=closed?withoutCurveSeamV2(points):points;
        if (unique.length<minimum) return {error:name+": pick at least "+minimum+" distinct points."};
        if (name==="Polyline") return {command:{type:"polyline",id:context.id,points:unique.map(xyz),closed}};
        if(hasInterpCurveOptionsV2(interpolation))return {prepareRequest:{
          type:"open_interp_curve" as const,bodyId:context.id,points:unique.map(xyz),...interpolation,
        }};
        const effectiveDegree=name==="Curve" && degree!==undefined?Math.min(degree,unique.length-1):degree;
        const prepareRequest:ExactPointCurvePreparationV2={type:"curve_points",bodyId:context.id,points:unique.map(xyz),
          mode:name==="Curve"?"controls":"interpolate",closed,...(effectiveDegree===undefined?{}:{degree:effectiveDegree})};
        return {prepareRequest};
      }
      return {
        prompt: name+": "+(points.length?"Next ":"First ")+kind+
          (canFinish?" · Enter finishes · Undo removes the last point":""),
        points,
        canFinish,
        options:{PersistentClose:persistentClose?"Yes":"No",
          ...(name==="InterpCrv"&&!persistentClose?interpCurveLabelsV2(interpolation):{}),
          ...(points.length?{Undo:""}:{}),...(points.length>=closedMinimum?{Close:""}:{})},
        step(input) {
          if (input.kind==="point") return add(input.point);
          if (input.kind==="finish") return finish(persistentClose);
          const text=input.text.trim().replace(/^_/,"");
          if (/^(u|undo)$/i.test(text)) return points.length ? make(points.slice(0,-1),degree,persistentClose,interpolation) : {error:name+": no point to undo."};
          const closeOption=/^(?:p|persistentclose)(?:\s*=\s*(yes|no))?$/i.exec(text);
          if (closeOption) {
            const closing=closeOption[1]?/^yes$/i.test(closeOption[1]):!persistentClose;
            return closing&&hasInterpCurveOptionsV2(interpolation)?{error:closedFitMessage}:
              make(points,degree,closing,interpolation);
          }
          if (/^(c|close)$/i.test(text)) return finish(true);
          const nextDegree=/^degree\s*=\s*(\d+)$/i.exec(text)?.[1];
          if (name!=="Polyline" && nextDegree!==undefined && allowedDegree(Number(nextDegree)))
            return make(points,Number(nextDegree),persistentClose,interpolation);
          if(name==="InterpCrv"){
            const option=readInterpCurveOptionV2(text,interpolation,context);
            if(option===null)return {error:"InterpCrv: use Knots=Uniform, Chord, SqrtChrd or Default; tangents take Chord, None or a direction vector."};
            if(option)return persistentClose&&hasInterpCurveOptionsV2(option)?{error:"InterpCrv: turn PersistentClose off to set explicit knots or tangents."}:
              make(points,degree,persistentClose,option);
          }
          const point=typedExactInputPointV2(text,context,prior);
          if (point) return add(point);
          const length=parseModelLength(text.replace(/^length\s*=\s*/i,""),context.units);
          if (name==="Polyline" && length!==null && length>EPS && prior && input.cursor) {
            const direction=minus(input.cursor,prior),span=between(input.cursor,prior);
            if (Number.isFinite(span) && span>EPS) return add(plus(prior,scale(direction,length/span)));
          }
          return {error:name+": enter coordinates"+(name==="Polyline"?" or aim and type a positive segment length":"")+"; unsupported options do not change geometry."};
        },
        hover:ghost?.hover,
        hoverInvalid:ghost?.invalidate,
        prepareAccepted:ghost?.prepareAccepted,
        acceptedPreview(){
          if(!points.length)return null;
          const sampled=ghost?.acceptedPreview();
          return {meshes:[],curves:sampled?[{kind:"Nurbs",points:sampled,closed:persistentClose}]:[],markers:points.map(q=>[...q]),
            guideLines:[...points.slice(1).map((to,i)=>({from:points[i],to,dashed:name!=="Polyline"})),...closingGuide(prior,points.length)]};
        },
        preview(point):InteractivePreview|null {
          if (!prior || !finite(point)) return null;
          const trailing=between(prior,point);
          const moving=trailing>EPS&&Number.isFinite(trailing);
          const sampled=ghost?.preview(point);
          return {
            meshes:[],curves:sampled?[{kind:"Nurbs",points:sampled,closed:persistentClose}]:[],markers:points.map(q=>[...q]),
            guideLines:[...points.slice(1).map((to,i)=>({from:points[i],to,dashed:name!=="Polyline"})),
              ...(moving?[{from:prior,to:point,dashed:true}]:[]),
              ...closingGuide(moving?point:prior,points.length+Number(moving))],
            ...(name==="Polyline" && moving?
              {dimensionLabel:formatMeasurement(trailing,1,context.units),dimensionAnchor:point}:{}),
          };
        },
      };
    };
    return make([],initialDegree===undefined?undefined:Number(initialDegree),closed,fit);
  },
});

export const pathExactPointCommandsV2:Readonly<Record<string,ExactPointDefinitionV2>>={
  Polyline:family("Polyline"),Curve:family("Curve"),InterpCrv:family("InterpCrv"),
};
