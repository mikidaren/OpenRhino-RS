import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import {t,type AppLanguage} from "../i18n/index";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelDisplayPickV2} from "./kernelReadProjectionV2";

export const modelCommandsV2=["FilletEdgeChain","VariableFilletEdge","ShellWithOpenings","SplitHeightfieldByPlane","DoorwayDifference"] as const;
type ModelCommand=typeof modelCommandsV2[number];
export const isModelCommandV2=(name:string):name is ModelCommand=>(modelCommandsV2 as readonly string[]).includes(name);
const dimensions={FilletEdgeChain:["radius"],VariableFilletEdge:["startradius","endradius"],ShellWithOpenings:["thickness"],SplitHeightfieldByPlane:[],DoorwayDifference:[]} as const;
export const needsFeatureArgsV2=(name:string)=>isModelCommandV2(name)&&dimensions[name].length>0;
function parameters(name:ModelCommand,raw:string,unit:MeasurementUnit){
  const allowed:readonly string[]=dimensions[name],values:Record<string,number>={};
  if(raw.length>256)return;
  if(raw.trim())for(const token of raw.trim().split(/\s+/)){
    const m=/^([a-z]+)=([^=]+)$/i.exec(token);
    if(!m)return;
    const key=m[1]!.toLowerCase();
    if(!allowed.includes(key)||Object.prototype.hasOwnProperty.call(values,key))return;
    const n=parseModelLength(m[2]!,unit);
    if(n===null||!Number.isFinite(n)||n<=0)return;
    values[key]=n;
  }
  return allowed.every(key=>Object.prototype.hasOwnProperty.call(values,key))?values:undefined;
}

type Intent="body"|"subObject";
type Ports={
  current():ExactAuthoringLeaseV2|undefined|null;
  owns(pick:KernelDisplayPickV2,intent:Intent):boolean;
  mintId():string;
  execute(lease:ExactAuthoringLeaseV2,command:object):Promise<{kind:string;code?:string}>;
  report(level:"info"|"error"|"result",message:string):void;
  language():AppLanguage;
  componentMode?(kind:"edge"|"face"|undefined):void;
  selectedComponents?():readonly KernelDisplayPickV2[];
};
type Draft={name:ModelCommand;lease:ExactAuthoringLeaseV2;args:Record<string,number>;picks:KernelDisplayPickV2[]};
const requiredComponent=(name:ModelCommand)=>name==="DoorwayDifference"?undefined:name==="FilletEdgeChain"||name==="VariableFilletEdge"?"edge" as const:"face" as const;
const same=(a:ExactAuthoringLeaseV2|null|undefined,b:ExactAuthoringLeaseV2)=>!!a&&a.documentId===b.documentId&&a.revision===b.revision;
const minimum={FilletEdgeChain:2,VariableFilletEdge:1,ShellWithOpenings:1,SplitHeightfieldByPlane:2,DoorwayDifference:2} as const;
const maximum={FilletEdgeChain:4096,VariableFilletEdge:1,ShellWithOpenings:Infinity,SplitHeightfieldByPlane:2,DoorwayDifference:2} as const;

/** Keep original pick capabilities, not caller-supplied topology strings. A whole-body
 * hit and a subobject hit may carry the same face ID but are not interchangeable.
 * Enter submits one revision-pinned Rust transaction; Escape discards the draft. */
export function createWorkbenchFeaturePickerV2(ports:Ports){
  let draft:Draft|undefined;
  const tr=(key:string)=>t(ports.language(),"feature."+key);
  const help=(d:Draft)=>ports.report("info",d.name+": "+tr(d.name)+ " ("+d.picks.length+")");
  function cancel(announce=true){if(!draft)return false;const d=draft;draft=undefined;ports.componentMode?.(undefined);if(announce)ports.report("info",d.name+": "+tr("cancelled"));return true;}
  function miss(){
    const d=draft;if(!d)return false;
    const intent=d.name==="DoorwayDifference"?"body":"subObject";
    if(!same(ports.current(),d.lease)||d.picks.some(p=>!ports.owns(p,intent))){
      cancel(false);ports.report("error",d.name+": "+tr("expired"));return false;
    }
    ports.report("info",d.name+": "+tr("notPicked")+" ("+d.picks.length+")");return true;
  }
  function start(name:ModelCommand,raw:string,unit:MeasurementUnit){
    cancel(false);
    const lease=ports.current(),args=parameters(name,raw,unit);
    if(!lease||!args){ports.report("info",name+": "+tr(lease?"args."+name:"unavailable"));return;}
    draft={name,lease,args,picks:[]};ports.componentMode?.(requiredComponent(name));
    if(requiredComponent(name))for(const hit of ports.selectedComponents?.()??[])pick(hit,"subObject");
    if(draft)help(draft);
  }
  function pick(p:KernelDisplayPickV2,intent:Intent){
    const d=draft;if(!d)return false;
    if(!same(ports.current(),d.lease)||!same(p,d.lease)){cancel(false);ports.report("error",d.name+": "+tr("expired"));return true;}
    const type=requiredComponent(d.name)??"body";
    const expected=type==="body"?"body":"subObject";
    const distinctBodies=d.name==="DoorwayDifference"||d.name==="SplitHeightfieldByPlane";
    if(!ports.owns(p,intent)||intent!==expected||(type!=="body"&&p.kind!==type)||
        d.picks.length>=maximum[d.name]||d.picks.some(x=>distinctBodies?x.bodyId===p.bodyId:x.bodyId!==p.bodyId||x.id===p.id)){
      help(d);return true;
    }
    d.picks.push(p);help(d);return true;
  }
  async function finish(){
    const d=draft;if(!d)return false;
    const intent=d.name==="DoorwayDifference"?"body":"subObject";
    if(!same(ports.current(),d.lease)||d.picks.some(p=>!ports.owns(p,intent))){
      cancel(false);ports.report("error",d.name+": "+tr("expired"));return true;}
    if(d.picks.length<minimum[d.name]){help(d);return true;}
    const [a,b]=d.picks;const {name,args}=d;
    draft=undefined;ports.componentMode?.(undefined);
    try {
      let command:object;
      switch(name){
        case "FilletEdgeChain":command={type:"fillet_edge_chain",body:a!.bodyId,edges:d.picks.map(p=>p.id),radius:args.radius,new_face:ports.mintId()};break;
        case "VariableFilletEdge":command={type:"variable_fillet_edge",target:{body:a!.bodyId,edge:a!.id},start_radius:args.startradius,end_radius:args.endradius,new_face:ports.mintId()};break;
        case "ShellWithOpenings":command={type:"shell_with_openings",body:a!.bodyId,opening_faces:d.picks.map(p=>p.id),inward_thickness:args.thickness};break;
        case "SplitHeightfieldByPlane":command={type:"split_heightfield_by_plane",roof:{body:a!.bodyId,face:a!.id},cutter:{body:b!.bodyId,face:b!.id},outputs:[ports.mintId(),ports.mintId()]};break;
        case "DoorwayDifference":command={type:"boolean",operation:"difference",left:a!.bodyId,right:b!.bodyId};break;
      }
      const r=await ports.execute(d.lease,command);
      ports.report(r.kind==="published"?"result":"error",name+": "+(r.kind==="published"?tr("published"):tr("refused")+" ("+(r.code??r.kind)+")"));
    }catch{ports.report("error",name+": "+tr("unconfirmed"));}
    return true;
  }
  function pickComponents(hits:readonly KernelDisplayPickV2[],mode:"add"|"remove"|"replace"){
    const d=draft;if(!d||!requiredComponent(d.name)||!same(ports.current(),d.lease))return [];
    if(mode==="remove"){d.picks=d.picks.filter(p=>!hits.some(h=>ports.owns(h,"subObject")&&h.bodyId===p.bodyId&&h.kind===p.kind&&h.id===p.id));help(d);}
    else {if(mode==="replace")d.picks=[];for(const h of hits)pick(h,"subObject");}
    return draft?[...draft.picks]:[];
  }
  return {start,pick,pickComponents,miss,finish,cancel,active:()=>!!draft};
}
