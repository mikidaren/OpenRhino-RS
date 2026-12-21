import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactCurveConstructionRequestV2} from "./exactCurveConstructionV2";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";

type XYZ=Readonly<{x:number;y:number;z:number}>;
type Name="Revolve"|"Sweep1"|"Sweep2";
export type ExactPointCurvePreparationV2 = Readonly<{
  type:"curve_points"; bodyId:string; points:readonly XYZ[]; mode:"controls"|"interpolate";
  degree?:number; closed:boolean;
}>;
export type ExactSurfaceFeatureV2 = ExactCurveConstructionRequestV2 | ExactPointCurvePreparationV2
  | Readonly<{type:"revolve";bodyId:string;profile:string;origin:XYZ;axis:XYZ;radians:number}>
  | Readonly<{type:"sweep1";bodyId:string;rail:string;profile:string}>
  | Readonly<{type:"sweep2";bodyId:string;railA:string;railB:string;profile:string}>;
export type PreparedSurfaceV2 = Readonly<{kind:"prepared";command:Readonly<Record<string,unknown>>}> |
  Readonly<{kind:"rejected";code:string}>;
type Ports=Readonly<{
  current:()=>ExactAuthoringLeaseV2|undefined|null;
  prepare:(lease:ExactAuthoringLeaseV2,feature:ExactSurfaceFeatureV2)=>Promise<PreparedSurfaceV2>;
  execute:(lease:ExactAuthoringLeaseV2,command:Readonly<Record<string,unknown>>)=>Promise<{kind:string;code?:string}>;
  report:(severity:"info"|"error"|"result",message:string)=>void;
  mintId:()=>string;
}>;
type AxisArgs=Readonly<{origin:XYZ;axis:XYZ;radians:number}>;
type Draft={name:Name;lease:ExactAuthoringLeaseV2;axis?:AxisArgs;picks:string[];busy:boolean};
const same=(a:ExactAuthoringLeaseV2|undefined|null,b:ExactAuthoringLeaseV2)=>
  !!a&&a.documentId===b.documentId&&a.revision===b.revision;
const scalar=(raw:string)=>/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(raw)?Number(raw):NaN;
const cues={Revolve:["profile"],Sweep1:["rail","profile"],Sweep2:["first rail","second rail","section"]} as const;
export const isExactSurfaceFeatureV2=(name:string):name is Name=>name==="Revolve"||name==="Sweep1"||name==="Sweep2";
function vec(raw:string,read:(token:string)=>number|null):XYZ|undefined{
  const parts=raw.split(",");if(parts.length!==3)return;
  const [x,y,z]=parts.map(read);
  if(x===null||y===null||z===null||![x,y,z].every(Number.isFinite))return;
  return {x,y,z};
}
function axisArgs(raw:string,units:MeasurementUnit):AxisArgs|undefined{
  const values=new Map<string,string>();
  for(const pair of raw.trim().split(/\s+/)){
    const p=/^(origin|axis|angle)=(\S+)$/i.exec(pair); if(!p)return;
    const key=p[1].toLowerCase();if(values.has(key))return;values.set(key,p[2]);
  }
  const origin=vec(values.get("origin")??"",v=>parseModelLength(v,units));
  const axis=vec(values.get("axis")??"",scalar),angle=scalar(values.get("angle")??"");
  if(!origin||!axis||!Number.isFinite(angle)||angle===0||Math.abs(angle)>360||
    !Number.isFinite(Math.hypot(axis.x,axis.y,axis.z))||Math.hypot(axis.x,axis.y,axis.z)===0)return;
  return {origin,axis,radians:angle*Math.PI/180};
}

/** Only minted picks from the current read frame can supply operands. The
 * final pick runs one revision-pinned command, never a chain of scene edits. */
export function createExactSurfacePickToolV2(ports:Ports){
  let pending:Draft|undefined;
  const help=(d:Draft)=>ports.report("info",`Exact ${d.name}: click the ${cues[d.name][d.picks.length]}. Esc cancels.`);
  function cancel(announce=true){
    if(!pending)return false;
    const name=pending.name;pending=undefined;
    if(announce)ports.report("info",`Exact ${name}: selection cancelled. No geometry changed.`);
    return true;
  }
  function start(name:string,raw:string,units:MeasurementUnit){
    if(!isExactSurfaceFeatureV2(name))return false;
    cancel(false);
    const lease=ports.current();
    if(!lease){ports.report("info",`Exact ${name}: open an exact document containing the source curves first.`);return true;}
    const axis=name==="Revolve"?axisArgs(raw,units):undefined;
    if(name==="Revolve"?!axis:!!raw.trim()){
      ports.report("info",name==="Revolve"?
        "Exact Revolve: enter Origin=x,y,z Axis=x,y,z Angle=degrees, then click the profile.":
        `Exact ${name}: run the command alone, then click the curves in order.`);
      return true;
    }
    pending={name,lease,axis,picks:[],busy:false};
    help(pending);return true;
  }
  async function pick(hit:ExactCurvePickV2){
    const d=pending;if(!d)return false;
    if(!same(ports.current(),d.lease)||!same(hit,d.lease)){
      cancel(false);ports.report("error",`Exact ${d.name}: selection expired. No geometry changed.`);return true;
    }
    if(d.busy)return true;
    if(hit.kind!=="curve"||!hit.entityId.trim()||d.picks.includes(hit.entityId)){help(d);return true;}
    d.picks.push(hit.entityId);
    if(d.picks.length<cues[d.name].length){help(d);return true;}
    d.busy=true;
    try{
      const [a,b,c]=d.picks,bodyId=ports.mintId();
      const feature:ExactSurfaceFeatureV2=d.name==="Revolve"?{type:"revolve",bodyId,profile:a,...d.axis!}:
        d.name==="Sweep1"?{type:"sweep1",bodyId,rail:a,profile:b}:
          {type:"sweep2",bodyId,railA:a,railB:b,profile:c};
      const prepared=await ports.prepare(d.lease,feature);
      if(pending!==d)return true;
      pending=undefined;
      if(!same(ports.current(),d.lease)){ports.report("error",`Exact ${d.name}: document changed. No geometry changed by this command.`);return true;}
      if(prepared.kind!=="prepared"){ports.report("error",`Exact ${d.name}: ${prepared.code}. No geometry changed.`);return true;}
      const result=await ports.execute(d.lease,prepared.command);
      ports.report(result.kind==="published"?"result":"error",result.kind==="published"?
        `Exact ${d.name}: published.`:`Exact ${d.name}: ${result.code??result.kind}. No mesh fallback was used.`);
    }catch{
      if(pending===d)pending=undefined;
      ports.report("error",`Exact ${d.name}: could not verify the edit. No mesh fallback was used.`);
    }
    return true;
  }
  return {start,pick,cancel};
}
