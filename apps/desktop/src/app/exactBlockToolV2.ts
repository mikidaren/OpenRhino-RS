import {useEffect,useMemo,useRef} from "react";
import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import {numeric} from "./exactTypedEditV2";
import type {CameraPreset,InteractiveSessionState,InteractiveViewportPointSource} from "../types/blueprint";
import type {CPlanePt,CPlaneState} from "../viewport/cplane";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {blockModelToDefinitionV2,exactBlockLayerV2,exactBlockLinesV2,exactBlockNameV2,findExactBlockDefinitionV2,
  planExactBlockDefinitionV2,planExactBlockInsertV2,type ExactBlockGraphV2,type ExactBlockLineV2,type ExactBlockPlanV2} from "./exactBlockDocumentV2";

type Name="Block"|"Insert"|"BlockEdit";
type Phase="selection"|"base"|"name"|"definition"|"point"|"scale"|"angle"|"member"|"start"|"end";
type Frame=Readonly<{view:KernelReadProjectionV2;owner:object;plane:CPlaneState;viewportGeneration:number;units:MeasurementUnit;
  layerName:string;preset?:CameraPreset}>;
type Definition=ExactBlockGraphV2["definitions"][number];
type Occurrence=ExactBlockGraphV2["instances"][number];
type Outcome={kind:string;revision?:number;message?:string;code?:string};
export type ExactBlockToolPortsV2={
  read():Frame|undefined;
  selection():readonly string[]|undefined;
  readSession():InteractiveSessionState|null;
  setSession(session:InteractiveSessionState|null):void;
  report(level:"info"|"error"|"result",text:string):void;
  submit(view:KernelReadProjectionV2,entityIds:readonly string[],prepare:(context:{
    graph:ExactBlockGraphV2;objectIds:readonly string[];
  })=>ExactBlockPlanV2):Promise<Outcome>;
  mint?():string;
};
type State={name:Name;phase:Phase;frame:Frame;session?:InteractiveSessionState;selection?:readonly string[];
  definition?:Definition;placement?:CPlanePt;scale?:number;occurrence?:Occurrence;lines?:ExactBlockLineV2[];
  line?:ExactBlockLineV2;first?:CPlanePt;firstWorld?:CPlanePt;pending?:boolean};
type InputOptions=Readonly<Partial<Record<"Name",string>>>;
export type ExactBlockOccurrencePickV2=Readonly<{instanceId:string;objectId?:string}>;
const pointPhases=new Set<Phase>(["base","point","start","end"]);
const step:Readonly<Record<Phase,number>>={selection:0,base:1,name:2,definition:0,point:1,scale:2,angle:3,member:1,start:2,end:3};
const same=(a:readonly string[]|undefined,b:readonly string[]|undefined)=>
  !!a&&!!b&&a.length===b.length&&a.every((value,i)=>value===b[i]);
const graph=(f:Frame):ExactBlockGraphV2|undefined=>f.view.documentGraph?.status==="ready"?f.view.documentGraph:undefined;
function worldPoint(text:string,units:MeasurementUnit):CPlanePt|undefined {
  const parts=text.replace(/^w(?=\s*[+-]?[.\d])/i,"").split(",");
  if(parts.length!==3)return;
  const xyz=parts.map(x=>parseModelLength(x,units));
  if(xyz.every(v=>v!==null))return xyz as CPlanePt;
}

export function createExactBlockToolV2(ports:()=>ExactBlockToolPortsV2){
  let active:State|undefined;
  const report=(level:"info"|"error"|"result",message:string)=>ports().report(level,message);
  const mint=():string=>ports().mint?.()??crypto.randomUUID();
  function clear(state=active){
    if(!state||state!==active)return;
    active=undefined;
    if(ports().readSession()===state.session)ports().setSession(null);
  }
  function current(state:State){
    const host=ports(),before=state.frame,now=host.read();
    return active===state&&now?.owner===before.owner&&now.view===before.view&&now.plane===before.plane&&
      now.viewportGeneration===before.viewportGeneration&&now.units===before.units&&now.layerName===before.layerName&&
      now.preset===before.preset&&host.readSession()===state.session&&
      (!state.selection||same(state.selection,host.selection()));
  }
  function stage(state:State,phase:Phase,prompt:string){
    const {frame,name}=state;
    const picking=pointPhases.has(phase);
    state.phase=phase;
    state.session={commandName:name,stepIndex:step[phase],prompt,options:phase==="selection"?{__selecting:"Yes"}:{},
      pickedPoints:state.firstWorld?[state.firstWorld]:state.placement?[state.placement]:[],canFinishWithEnter:phase==="selection"||phase==="scale"||phase==="angle",
      pickConstraint:{kind:"cplane"},selectedTargetIds:[],sourceCurve:null,
      viewportPointFrame:picking?Object.freeze({plane:frame.plane,preset:frame.preset??"perspective"}):undefined,
      exactTransformPostSelect:phase==="selection"?()=>current(state):undefined,
      exactDocumentText:tool.text,exactDocumentFinish:()=>{tool.text("");},
      exactDocumentPoint:tool.point,exactDocumentCancel:tool.cancel};
    ports().setSession(state.session);
    report("info",prompt);
  }
  function pointPrompt(state:State,definition:Definition){
    state.definition=definition;
    stage(state,"point","Insert: pick the insertion point or enter world x,y,z.");
  }
  function memberPrompt(state:State,line:ExactBlockLineV2){
    state.line=line;
    stage(state,"start",state.occurrence?"BlockEdit: pick the replacement line start in the selected instance."
      :"BlockEdit: pick or type the replacement line start in definition coordinates.");
  }
  function editPrompt(state:State,definition:Definition,picked?:ExactBlockOccurrencePickV2){
    const g=graph(state.frame)!;
    state.definition=definition;
    const lines=exactBlockLinesV2(g,definition);
    state.lines=lines;
    if(!lines.length){
      report("info","BlockEdit: no direct exact line members. This tool cannot add/remove members or rebuild a body from its display.");clear(state);return;
    }
    if(picked){
      const hit=g.instances.find(i=>i.id===picked.instanceId&&i.definition===definition.id&&i.owner.kind==="model"&&i.mode==="normal");
      if(!hit){report("info","BlockEdit: that block instance is not editable.");clear(state);return;}
      if(!blockModelToDefinitionV2([hit.metre_transform[0][3],hit.metre_transform[1][3],hit.metre_transform[2][3]],hit)){
        report("info","BlockEdit: this transformed occurrence cannot round-trip exact points. Run BlockEdit with its definition name instead.");
        clear(state);return;
      }
      state.occurrence=hit;
      if(picked.objectId){
        const line=lines.find(l=>l.objectId===picked.objectId);
        if(line){memberPrompt(state,line);return;}
        if(!definition.members.includes(picked.objectId)){
          report("info","BlockEdit: nested member editing is not supported; choose its definition by name.");clear(state);return;
        }
        // A double-click on any direct leaf enters that block. Only supported
        // straight-line members are offered as replacement targets.
      }
    }
    if(lines.length===1){memberPrompt(state,lines[0]!);return;}
    stage(state,"member",`BlockEdit: choose a line number (1–${lines.length}) in definition order.`);
  }
  function failure(result:Outcome,fallback:string){
    return result.kind==="quarantined"?"the kernel outcome could not be confirmed":result.message??result.code??fallback;
  }
  async function run(state:State,selection:readonly string[],prepare:Parameters<ExactBlockToolPortsV2["submit"]>[2],message:string){
    if(state.pending||!current(state))return;
    state.pending=true;
    try{
      const result=await ports().submit(state.frame.view,selection,prepare);
      if(active!==state)return;
      if(result.kind==="published")report("result",message);
      else if(result.kind==="unchanged")report("info",state.name+": unchanged.");
      else report("error",state.name+": "+failure(result,"native operation refused")+".");
    }catch{if(active===state)report("error",state.name+": the kernel outcome could not be confirmed.");}
    finally{clear(state);}
  }
  async function define(state:State,name:string){
    if(state.pending||!current(state)||!state.selection?.length)return;
    state.pending=true;
    const before=state.frame,definitionId=mint();
    let defined=false;
    try{
      const result=await ports().submit(before.view,state.selection,({graph,objectIds})=>{
        if(!exactBlockLayerV2(graph,before.layerName))return {error:"The current exact layer is not writable."};
        return planExactBlockDefinitionV2(graph,objectIds,definitionId,name);
      });
      if(result.kind!=="published"){
        report("error","Block: "+failure(result,"definition was not published")+".");return;
      }
      defined=true;
      const latest=ports().read();
      if(!latest||latest.owner!==before.owner||latest.view.documentId!==before.view.documentId||
        latest.view.revision!==result.revision||active!==state||ports().readSession()!==state.session)
        {report("error","Block: definition created; the original occurrence was not inserted. Use Insert to place it.");return;}
      const inserted=await ports().submit(latest.view,[],({graph})=>{
        const definition=graph.definitions.find(d=>d.id===definitionId);
        return definition?planExactBlockInsertV2(graph,definition,before.layerName,mint(),[0,0,0],1,0,before.plane):
          {error:"The new block definition is unavailable."};
      });
      if(inserted.kind==="published")report("result",`Block: created “${name}” and placed its original occurrence (two Undo steps).`);
      else report("error",`Block: “${name}” was defined, but its original occurrence was not confirmed: ${failure(inserted,"Insert refused")}. Check the model before repeating Insert.`);
    }catch{
      report("error",defined?"Block: definition created; initial occurrence could not be confirmed. Check the model before repeating Insert."
        :"Block: the kernel outcome could not be confirmed.");
    }finally{clear(state);}
  }
  function applyPoint(state:State,p:CPlanePt){
    if(!p.every(Number.isFinite))return;
    switch(state.phase){
      case "base":
        if(p.some(v=>v!==0)){report("info","Block: the exact engine currently supports only the world origin as a definition datum.");return;}
        state.placement=[...p];stage(state,"name","Block: enter the block name to define it and place the original occurrence.");return;
      case "point":
        state.placement=[...p];stage(state,"scale","Insert: enter scale (Enter = 1).");return;
      case "start": case "end":{
        const local=blockModelToDefinitionV2(p,state.occurrence);
        if(!local){report("info","BlockEdit: the point cannot be represented exactly in the definition coordinates.");return;}
        if(state.phase==="start"){
          state.first=local;state.firstWorld=[...p];
          stage(state,"end","BlockEdit: pick the replacement line end; all linked occurrences will update.");return;
        }
        const line=state.line!,start=state.first!,definition=state.definition!;
        if(Math.hypot(...start.map((x,i)=>local[i]!-x))<=1e-9){report("info","BlockEdit: choose a different line end.");return;}
        return run(state,[],({graph})=>
          exactBlockLinesV2(graph,definition).some(x=>x.objectId===line.objectId&&x.entityId===line.entityId)
            ?{edit:{kind:"block",edit:{operation:"edit_geometry",definition:definition.id,object:line.objectId,
              replacement:{kind:"line",id:line.entityId,start,end:local}}}}
            :{error:"The selected definition member is no longer available."},
          "BlockEdit: updated the shared exact line in all linked occurrences.");
      }
    }
  }
  const tool={
    start(name:Name,options:InputOptions={},picked?:ExactBlockOccurrencePickV2){
      const host=ports(),f=host.read();
      if(active||host.readSession())return;
      if(!f){report("info",name+": open a current exact Rhino model viewport.");return;}
      const state:State={name,frame:f,phase:"selection"};
      active=state;
      if(name==="Block"){
        const chosen=host.selection();
        if(chosen?.length){state.selection=[...chosen];stage(state,"base","Block: pick the world origin as the insertion base point.");}
        else stage(state,"selection","Block: select exact objects, then press Enter.");
        return;
      }
      const g=graph(f);
      if(!g?.definitions.length){report("info",name+": no exact block definitions are available.");clear(state);return;}
      const hit=picked&&g.instances.find(i=>i.id===picked.instanceId);
      const def=hit?g.definitions.find(d=>d.id===hit.definition):findExactBlockDefinitionV2(g,options.Name??"");
      if(def){
        if(name==="Insert")pointPrompt(state,def);
        else editPrompt(state,def,picked);
      }else if(picked){report("info","BlockEdit: this occurrence is no longer available.");clear(state);}
      else stage(state,"definition",name+": enter the name of an existing definition.");
    },
    owns:()=>!!active,
    cancel(){if(active&&!active.pending)clear(active);},
    reconcile(){if(active&&!active.pending&&!current(active))clear(active);},
    point(p:CPlanePt,source?:InteractiveViewportPointSource){
      const state=active;
      if(state&&!state.pending&&current(state)&&source?.generation===state.frame.viewportGeneration&&
        source.session===state.session&&source.frame===state.session?.viewportPointFrame)return applyPoint(state,p);
    },
    text(raw:string){
      const state=active;
      if(!state)return false;
      if(state.pending)return true;
      if(!current(state)){clear(state);return true;}
      const text=raw.trim();
      if(pointPhases.has(state.phase)){
        const point=worldPoint(text,state.frame.units);
        if(point)void applyPoint(state,point);else report("info",state.session!.prompt);
        return true;
      }
      switch(state.phase){
        case "selection":{
          const chosen=ports().selection();
          if(!text&&chosen?.length){state.selection=[...chosen];stage(state,"base","Block: pick the world origin as the insertion base point.");}
          else report("info",state.session!.prompt);
          break;
        }
        case "name":{
          const name=exactBlockNameV2(text.replace(/^name\s*=\s*/i,""));
          if(name)void define(state,name);else report("info","Block: use a nonempty name of at most 128 characters.");
          break;
        }
        case "definition":{
          const definition=findExactBlockDefinitionV2(graph(state.frame),text.replace(/^name\s*=\s*/i,""));
          if(!definition)report("info",state.name+": block name missing or ambiguous.");
          else if(state.name==="Insert")pointPrompt(state,definition);
          else editPrompt(state,definition);
          break;
        }
        case "member":{
          const number=numeric(text);
          const line=number!==null&&Number.isSafeInteger(number)?state.lines?.[number-1]:undefined;
          if(line)memberPrompt(state,line);else report("info",state.session!.prompt);
          break;
        }
        case "scale":{
          const scale=text?numeric(text):1;
          if(scale!==null&&scale>0){state.scale=scale;stage(state,"angle","Insert: enter rotation in degrees (Enter = 0).");}
          else report("info","Insert: scale must be positive.");
          break;
        }
        case "angle":{
          const angle=text?numeric(text):0, definition=state.definition!;
          if(angle===null)report("info","Insert: enter a finite rotation in degrees.");
          else void run(state,[],({graph})=>planExactBlockInsertV2(graph,definition,state.frame.layerName,mint(),
            state.placement!,state.scale!,angle,state.frame.plane),`Inserted linked block “${definition.name}”.`);
          break;
        }
      }
      return true;
    },
  };
  return tool;
}
export function useExactBlockToolV2(ports:ExactBlockToolPortsV2){
  const latest=useRef(ports);latest.current=ports;
  const tool=useMemo(()=>createExactBlockToolV2(()=>latest.current),[]);
  useEffect(()=>{tool.reconcile();});
  useEffect(()=>()=>tool.cancel(),[tool]);
  return tool;
}
