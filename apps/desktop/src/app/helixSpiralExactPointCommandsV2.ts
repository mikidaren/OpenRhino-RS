import {formatMeasurement,parseModelLength} from "../core/measurement";
import type {InteractivePreview} from "../types/blueprint";
import {crossPt,dotPt} from "../viewport/cplane";
import type {ExactPointDefinitionV2,ExactPointDraftV2} from "./exactPointCommandV2";
import type {ExactSpiralPreparationV2} from "./exactSurfacePickToolV2";
import {typedExactInputPointV2} from "./pathExactPointCommandsV2";
import type {Pt} from "./types";

type Mode="turns"|"pitch";
type Context=Parameters<ExactPointDefinitionV2["start"]>[1];
type Options={turns:number;pitch?:number;mode:Mode;diameter:boolean;reverse:boolean;flat:boolean;vertical:boolean;
  tolerance:number;pending?:Mode|"tolerance"};
type Axis={normal:Pt;height:number};
type Ring={direction:Pt;radius:number};
const TOL=1e-9, TAU=2*Math.PI;
// Match the desktop curve-cache ceiling; keep ordinary hover ghosts smaller.
const MAX_PREVIEW_SEGMENTS=32_768;
function previewSegments(turns:number):number|undefined{
  const revolutions=Math.abs(turns);
  // Never draw chords spanning more than a quarter-turn, which can alias the winding.
  if(revolutions*4>MAX_PREVIEW_SEGMENTS)return;
  return Math.min(MAX_PREVIEW_SEGMENTS,Math.max(24,Math.min(1024,Math.ceil(revolutions*32)),Math.ceil(revolutions*8)));
}
const finite=(p:Pt)=>p.every(Number.isFinite);
const xyz=([x,y,z]:Pt)=>({x,y,z});
const add=(a:Pt,b:Pt):Pt=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
const sub=(a:Pt,b:Pt):Pt=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
const mul=(p:Pt,k:number):Pt=>[p[0]*k,p[1]*k,p[2]*k];
const rejecting=(error:string)=>({error});
const planar=(p:Pt,axis:Pt)=>sub(p,mul(axis,dotPt(p,axis)));
function unit(p:Pt,length=Math.hypot(...p)):Pt|undefined{
  return length>TOL&&Number.isFinite(length)?mul(p,1/length):undefined;
}
const yn=(enabled:boolean)=>enabled?"Yes":"No";
function toggle(value:string|undefined,current:boolean){
  return value===undefined?!current:/^yes$/i.test(value)?true:/^no$/i.test(value)?false:undefined;
}

function command(spiral:boolean):ExactPointDefinitionV2{
  function initialize(raw:string,context:Context,settings:Options={turns:3,mode:"turns",diameter:false,reverse:false,flat:spiral,vertical:false,tolerance:1e-6}):ExactPointDraftV2|undefined{
    const cp=context.plane,normal=unit(crossPt(cp.xAxis,cp.yAxis));
    if(!normal)return;
    const up=normal,label=(r:number)=>formatMeasurement(r,1,context.units);
    const length=(s:string)=>parseModelLength(s,context.units);
    const basis=(n:Pt)=>unit(planar(cp.xAxis,n))??unit(planar(cp.yAxis,n))!;
    function option(o:Options,text:string,derivedPitch?:number):Options|undefined{
      const token=/^_?(\w+)(?:\s*=\s*(.*))?$/i.exec(text);
      if(!token)return;
      const key=token[1].toLowerCase(),value=token[2]?.trim();
      if(key==="turns"||key==="pitch"){
        if(value===undefined)return {...o,pending:key};
        const n=key==="pitch"?length(value):Number(value);
        if(n!==null&&Number.isFinite(n)&&n!==0&&value!==""&&(key==="turns"||n>0))
          return key==="turns"?{...o,turns:Math.abs(n),reverse:n<0||o.reverse,mode:key,pending:undefined}:
            {...o,pitch:n,mode:key,pending:undefined};
      }
      if(key==="tolerance"){
        if(value===undefined)return {...o,pending:"tolerance"};
        const tolerance=length(value);
        if(tolerance!==null&&tolerance>0)return {...o,tolerance,pending:undefined};
      }
      if(key==="mode"){
        const mode=value?.toLowerCase()??(o.mode==="turns"?"pitch":"turns");
        if(mode==="turns")return {...o,mode,pending:undefined};
        if(mode==="pitch"){
          const pitch=o.pitch??derivedPitch;
          return pitch?{...o,mode,pitch,pending:undefined}:{...o,pending:"pitch"};
        }
      }
      if(key==="reversetwist"){
        const reverse=toggle(value,o.reverse);
        if(reverse!==undefined)return {...o,reverse,pending:undefined};
      }
      if(key==="diameter"||key==="radius"){
        if(value===undefined)return {...o,diameter:key==="diameter"&&!o.diameter,pending:undefined};
        const diameter=toggle(value,o.diameter);
        if(diameter!==undefined)return {...o,diameter:key==="diameter"?diameter:!diameter,pending:undefined};
      }
      if(key==="vertical"){
        const vertical=value===undefined?true:toggle(value,o.vertical);
        if(vertical!==undefined)return {...o,vertical,flat:vertical?false:o.flat,pending:undefined};
      }
      if(spiral&&key==="flat"){
        const flat=value===undefined?true:toggle(value,o.flat);
        if(flat!==undefined)return {...o,flat,vertical:flat?false:o.vertical,pending:undefined};
      }
    }
    for(const token of raw.trim().split(/\s+(?=_?(?:Turns|Pitch|Mode|ReverseTwist|Radius|Diameter|Flat|Vertical|Tolerance)\b)/i).filter(Boolean)){
      const next=option(settings,token);
      if(!next)return;
      settings=next;
    }
    function draft(o:Options,center?:Pt,axis?:Axis,start?:Ring):ExactPointDraftV2{
      const n=axis?.normal??up,height=axis?.height??0;
      const end=center&&add(center,mul(n,height)),axisReady=!!center&&(o.flat||!!axis);
      const startPoint=center&&start&&add(center,mul(start.direction,start.radius));
      const points=center?[center,...(axis&&end?[end]:[]),...(startPoint?[startPoint]:[])]:[];
      const prompt=o.pending==="turns"?"Enter the number of turns:":o.pending==="pitch"?"Enter the pitch:":
        o.pending==="tolerance"?"Enter the NURBS approximation tolerance:":
        !center?(o.flat?"Center of spiral:":"Start of axis:"):
          !axisReady?"End of axis, or enter its length:":
            start?(o.diameter?"Second diameter:":"Second radius:"):
              o.diameter?"Diameter and start point:":"Radius and start point:";
      const extent=(a:number,b:number)=>o.flat?Math.abs(b-a):height;
      const pitchFor=(a:number,b:number)=>extent(a,b)/o.turns;
      const turnsFor=(a:number,b:number)=>o.mode==="pitch"?extent(a,b)/o.pitch!:o.turns;
      const endCircle=spiral&&start?end:center, reference=basis(n);
      function ring(point:Pt,base:Pt):Ring{
        const radial=planar(sub(point,base),n),radius=Math.hypot(...radial);
        return {direction:unit(radial,radius)??reference,radius:o.diameter?radius/2:radius};
      }
      function request(first:Ring,radiusEnd:number):ExactSpiralPreparationV2|undefined{
        const turns=turnsFor(first.radius,radiusEnd);
        if(!center||!Number.isFinite(turns)||turns<=0||![first.radius,radiusEnd].every(r=>Number.isFinite(r)&&r>=0)||
            (first.radius===0&&radiusEnd===0))return;
        const x=first.direction,y=crossPt(n,x);
        return {type:"spiral_curve",bodyId:context.id,frame:{origin:xyz(center),x_axis:xyz(x),y_axis:xyz(y),normal:xyz(n)},
          radiusStart:first.radius,radiusEnd,height,turns:o.reverse?turns:-turns,tolerance:o.tolerance};
      }
      function radialPick(picked:Ring){
        if(spiral&&!start&&Number.isFinite(picked.radius))return draft(o,center,axis,picked);
        const prepareRequest=request(start??picked,picked.radius);
        return prepareRequest?{prepareRequest}:rejecting("Use a nonzero radius and a valid pitch or turn count.");
      }
      function pickAxis(origin:Pt,point:Pt):Axis|undefined{
        const d=sub(point,origin),h=dotPt(d,up),vector=o.vertical?mul(up,h):d;
        const size=Math.hypot(...vector),direction=unit(vector,size);
        return direction&&{normal:direction,height:size};
      }
      function pick(p:Pt){
        if(!finite(p)||o.pending)return rejecting(prompt);
        if(!center)return draft(o,p);
        if(!axisReady){
          const chosen=pickAxis(center,p);
          return chosen?draft(o,center,chosen):rejecting("Choose a distinct axis endpoint.");
        }
        return radialPick(ring(p,endCircle!));
      }
      const guides=():InteractivePreview["guideLines"]=>[
        ...(axis&&center&&end?[{from:center,to:end,dashed:true}]:[]),
        ...(center&&startPoint?[{from:center,to:startPoint,dashed:true}]:[]),
      ];
      return {
        prompt,points,planePolicy:axisReady?"plane":"free",
        rebaseEmpty:next=>initialize("",next,o)!,
        ...(axisReady&&endCircle?{plane:{...cp,origin:endCircle,xAxis:reference,yAxis:crossPt(n,reference)}}:{}),
        ...(center&&!axisReady&&o.vertical?{pickConstraint:{kind:"surface-distance" as const,basePoint:center,axis:up}}:{}),
        options:{Mode:o.mode==="turns"?"Turns":"Pitch",Turns:o.mode==="turns"?String(o.turns):axis?String(turnsFor(0,0)):"",
          Pitch:o.mode==="pitch"?label(o.pitch!):height?label(pitchFor(0,0)):"",
          ReverseTwist:yn(o.reverse),Diameter:yn(o.diameter),Vertical:yn(o.vertical),Tolerance:label(o.tolerance),
          ...(spiral?{Flat:yn(o.flat)}:{})},
        step(input){
          if(input.kind==="finish")return rejecting(prompt);
          if(input.kind==="point")return pick(input.point);
          const text=input.text.trim().replace(/^_/,"");
          if(/^(u|undo)$/i.test(text))return o.pending?draft({...o,pending:undefined},center,axis,start):
            start?draft(o,center,axis):axis?draft(o,center):center?draft(o):rejecting("No point to undo.");
          const changed=option(o,o.pending&&!text.includes("=")&&/^[-+.\d]/.test(text)?o.pending+"="+text:text,
            height?pitchFor(0,0):undefined);
          if(changed)return o.flat!==changed.flat||o.vertical!==changed.vertical?draft(changed,center):draft(changed,center,axis,start);
          if(o.pending)return rejecting(prompt);
          const coord=typedExactInputPointV2(text,context,points[points.length-1]);
          if(coord)return pick(coord);
          if(!center)return rejecting(prompt);
          const explicit=/^(radius|diameter)\s*=\s*(.+)$/i.exec(text);
          const value=length(explicit?.[2]??text);
          if(value===null)return rejecting(prompt);
          if(!axisReady){
            if(explicit)return rejecting(prompt);
            const aimed=input.cursor&&pickAxis(center,input.cursor)?.normal;
            return pick(add(center,mul(aimed??up,value)));
          }
          if(value<0)return rejecting("Enter a nonnegative radius or diameter.");
          const direction=input.cursor?ring(input.cursor,endCircle!).direction:reference;
          const diameter=explicit?explicit[1].toLowerCase()==="diameter":o.diameter;
          return radialPick({direction,radius:diameter?value/2:value});
        },
        preview(point){
          const display:InteractivePreview={curves:[],meshes:[],markers:points,guideLines:guides()};
          if(!center)return {...display,markers:[point]};
          if(!axisReady){
            const candidate=pickAxis(center,point);
            if(!candidate)return display;
            const to=add(center,mul(candidate.normal,candidate.height));
            return {...display,guideLines:[{from:center,to,dashed:true}],dimensionLabel:label(candidate.height),dimensionAnchor:to};
          }
          const picked=ring(point,endCircle!),radiusPoint=add(endCircle!,mul(picked.direction,picked.radius));
          if(!finite(radiusPoint))return display;
          display.guideLines.push({from:endCircle!,to:radiusPoint,dashed:true});
          const first=start??picked,geometry=spiral&&!start?undefined:request(first,picked.radius);
          // Ideal display guide only; the stored geometry is the native bounded NURBS.
          const samples=geometry&&previewSegments(geometry.turns);
          if(geometry&&samples){
            const x=first.direction,y=crossPt(n,x);
            const curve=Array.from({length:samples+1},(_,i)=>{
              const t=i/samples,angle=(t*geometry.turns%1)*TAU,r=first.radius+(picked.radius-first.radius)*t;
              return xyz(add(center,add(mul(n,height*t),add(mul(x,r*Math.cos(angle)),mul(y,r*Math.sin(angle))))));
            });
            display.curves.push({kind:"Nurbs",closed:false,points:curve});
          }
          const summary=geometry?" · "+Number(Math.abs(geometry.turns).toPrecision(6))+" turns · Approx. NURBS":"";
          return {...display,dimensionAnchor:radiusPoint,dimensionLabel:label(picked.radius*(o.diameter?2:1))+summary+
              (geometry&&!samples?" · Guide preview only (too many turns to display)":"")};
        },
      };
    }
    return draft(settings);
  }
  return {start:initialize};
}

export const helixSpiralExactPointCommandsV2={Helix:command(false),Spiral:command(true)};
