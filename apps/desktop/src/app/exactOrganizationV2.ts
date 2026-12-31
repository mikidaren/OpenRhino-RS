import {useRef} from "react";
import {planExactLayerIsolationV2,planExactLayerReleaseV2} from "./exactNativeLayerIsolationV2";
import type {MeasurementUnit} from "../core/measurement";
import type {ParsedCommand} from "../rhino/commands";
import {viewportInteractionGeneration,viewportInteractionProfile} from "../rhino/interactionPreference";
import type {InteractiveSessionState} from "../types/blueprint";
import type {CPlaneState} from "../viewport/cplane";
import type {ExactLineToolPortsV2} from "./exactLineAppToolV2";
import {runExactDocumentEditV2,type ExactDocumentEditHostV2,type ExactDocumentEditResultV2} from "./exactDocumentEditV2";
import {prepareExactGroupEditV2} from "./exactGroupEditV2";
import {isExactPropertyCommandV2,exactPropertyLayerNameV2,prepareExactPropertiesV2,
  startExactPropertyPostSelectV2,startExactProtectedPropertyPickV2} from "./exactPropertiesV2";
import {useExactBlockToolV2,type ExactBlockOccurrencePickV2} from "./exactBlockToolV2";

type BlockCommand="Block"|"Insert"|"BlockEdit";
export const isExactOrganizationNameV2=(name:string)=>isExactPropertyCommandV2(name)||
  ["Group","Ungroup","Block","Insert","BlockEdit","ExplodeBlock","BlockManager","SelBlockInstance","Cut","LayIso","LayUniso"].includes(name);
type Ports=ExactDocumentEditHostV2&{
  selection():readonly string[]|undefined;
  hasSubSelection():boolean;
  sessionState():InteractiveSessionState|null;
  present(session:InteractiveSessionState|null):void;
  clear():void;
  report:ExactLineToolPortsV2["report"];
  readLayer():string;
  layerExists(name:string):boolean;
  readPlane():CPlaneState;
  readUnits():MeasurementUnit;
  modelAllowed():boolean;
  selectionAllowed():boolean;
  pickAllowed():boolean;
  startPencil(instance:string):void;
  selectedBlock?():ExactBlockOccurrencePickV2|undefined;
};
export function useExactOrganizationV2(p:Ports){
  const isolation=useRef<{owner:object;documentId:string;hidden:readonly string[]}|null>(null);
  const frame=()=>{
    const view=p.view(),owner=p.owner();
    if(!view||!owner||!p.modelAllowed())return;
    return {view,owner,plane:p.readPlane(),units:p.readUnits(),layerName:p.readLayer(),viewportGeneration:viewportInteractionGeneration()};
  };
  // Placement / shared-definition line picking still uses the existing
  // proven single-perspective frame, not an unimplemented multi-pane point tool.
  const block=useExactBlockToolV2({read:()=>p.pickAllowed()?frame():undefined,selection:p.selection,readSession:p.sessionState,setSession:p.present,report:p.report,
    submit:(view,ids,prepare)=>{
      const layer=p.readLayer();
      // Block commands must never publish Initialize/Layer/Attach as separate
      // history entries before the user's one native edit.
      return runExactDocumentEditV2(p,view,ids,p.layerExists(layer)?[layer]:[],prepare,"forbid");
    },
  });
  function report(name:string,result:ExactDocumentEditResultV2) {
    if(result.kind==="published"||result.kind==="unchanged"){
      if(result.kind==="published")p.clear();
      p.report("result",name+(result.kind==="published"?": exact document updated.":": already in that state."));
    }else p.report("error",name+": "+(result.kind==="rejected"?(result.message??result.code):"native edit was not confirmed."));
  }
  async function run(parsed:ParsedCommand,ownsAiSession?:()=>boolean,explodeCurves?:()=>void):Promise<boolean>{
    const n=parsed.spec.name;
    if(!isExactOrganizationNameV2(n)&&n!=="Explode")return false;
    const start=frame();
    if(!start||parsed.inMacro||ownsAiSession||p.sessionState()){
      p.report("info",n+": finish the active command and use a standalone Rhino exact document. No state changed.");
      return true;
    }
    if(n==="Cut"){
      p.report("info","Cut: the native session has no lossless mixed-object clipboard paste. Use Delete for removal with Undo. Neither geometry nor clipboard changed.");
      return true;
    }
    if(n==="Explode"||n==="ExplodeBlock"){
      const selected=p.selection()??[];
      const graph=start.view.documentGraph;
      const apply=async()=>{
        const ids=p.selection()??[];
        if(n==="Explode"&&explodeCurves&&!hasExplodableOrganization()){explodeCurves();return;}
        const done=await runExactDocumentEditV2(p,start.view,ids,[],ctx=>{
          const grouped=prepareExactGroupEditV2("Ungroup",ctx.graph,ctx.objectIds);
          if(n==="Explode"&&grouped.kind==="ready")return {edit:grouped.edit};
          const root=ctx.graph.instances.find(i=>i.id===ctx.objectIds[0]&&i.owner.kind==="model"&&i.mode==="normal");
          if(ctx.objectIds.length!==1||!root)return {error:"Select one editable block occurrence or complete group."};
          const definition=ctx.graph.definitions.find(d=>d.id===root.definition);
          if(!definition)return {error:"Block definition is missing."};
          const outputs=definition.members.map(member=>{
            const object=ctx.graph.objects.find(o=>o.id===member&&o.owner.kind==="definition"&&o.owner.id===definition.id);
            const nested=ctx.graph.instances.find(i=>i.id===member&&i.owner.kind==="definition"&&i.owner.id===definition.id);
            return object||nested?{source_member:member,object_id:crypto.randomUUID(),entity_id:object?crypto.randomUUID():null}:undefined;
          });
          if(!outputs.length||outputs.some(o=>!o))return {error:"A direct block member is missing; no geometry changed."};
          return {edit:{kind:"block",edit:{operation:"explode_level",root:root.id,outputs}}};
        },"forbid");
        report(n,done);
      };
      if(!p.selectionAllowed()||p.hasSubSelection()){p.report("info",n+": select whole editable objects first.");return true;}
      if(selected.length)await apply();
      else {
        if(graph?.status!=="ready"){p.report("info",n+": open an authored native document first.");return true;}
        const mode:InteractiveSessionState={commandName:n,stepIndex:0,options:{__selecting:"Yes"},selectedTargetIds:[],pickedPoints:[],
          prompt:n+": select objects to explode, then press Enter.",pickConstraint:{kind:"cplane"},canFinishWithEnter:true,
          exactTransformPostSelect:()=>p.view()===start.view&&p.selectionAllowed()&&p.sessionState()===mode,
          exactDocumentFinish(){if(p.view()!==start.view||!p.selectionAllowed()||p.sessionState()!==mode||!p.selection()?.length)return;p.present(null);void apply();}};
        p.present(mode);
      }
      return true;
    }
    if(n==="BlockManager"||n==="SelBlockInstance"){
      const graph=start.view.documentGraph;
      if(graph?.status!=="ready"){p.report("info",n+": open an authored native document first.");return true;}
      if(n==="BlockManager"){
        const filter=(parsed.options.Name??"").trim().toLowerCase();
        const defs=filter?graph.definitions.filter(d=>d.name.toLowerCase()===filter):graph.definitions;
        const summary=defs.length
          ? defs.map(d=>`${d.name} (${graph.instances.filter(i=>i.definition===d.id).length})`).join(", ")
          : (filter?`no definition named "${parsed.options.Name}".`:"no block definitions.");
        p.report("info",`BlockManager: ${defs.length} definition(s), ${graph.instances.length} instance(s) — ${summary}`);
        return true;
      }
      if(n==="SelBlockInstance"){
        const layerMap=new Map(graph.layers.map(l=>[l.id,l]));
        const isEligible=(inst:typeof graph.instances[number])=>{
          if(inst.owner.kind!=="model"||inst.mode!=="normal")return false;
          const seen=new Set<string>();let cur=layerMap.get(inst.layer);
          while(cur&&!seen.has(cur.id)){
            seen.add(cur.id);
            if(!cur.visible||cur.locked)return false;
            cur=cur.parent?layerMap.get(cur.parent):undefined;
          }
          return true;
        };
        const visible=graph.instances.filter(isEligible);
        const count=visible.length;
        p.report("info",`SelBlockInstance: ${count} visible unlocked block instance(s) in exact document${count?": "+visible.map(i=>i.name).join(", "):"."}`);
        return true;
      }
      return true;
    }
    if(n==="Block"||n==="Insert"||n==="BlockEdit"){
      if(!p.pickAllowed()){
        p.report("info",n+": exact point placement and definition editing currently require one unclipped Perspective viewport. No state changed.");return true;
      }
      const name=parsed.options.Name;
      if(parsed.explicitOptions&&[...parsed.explicitOptions].some(key=>key.toLowerCase()!=="name")){
        p.report("info",n+": use viewport points and command-line prompts for the placement options.");return true;
      }
      block.start(n as BlockCommand,name?{Name:name}:undefined,n==="BlockEdit"?p.selectedBlock?.():undefined);
      return true;
    }

    // Show/Unlock affect authored document modes even when no geometry is
    // pickable (for example a clipped model view). All other organization
    // commands still require provable current viewport selection.
    const global=n==="Show"||n==="Unlock"||n==="UnlockAll"||n==="LayUniso";
    if(!global&&!p.selectionAllowed()){
      p.report("info",n+": select whole exact objects in an unclipped model viewport. No state changed.");return true;
    }
    const current=()=>{const next=frame();return (global||p.selectionAllowed())&&
      next?.owner===start.owner&&next.view===start.view&&next.viewportGeneration===start.viewportGeneration;};
    const common={current,session:p.sessionState,present:p.present,report:p.report};
    const selected=p.selection();
    if(n==="LayIso"||n==="LayUniso"){
      const apply=async()=>{
        if(!current())return;
        const graph=start.view.documentGraph;
        if(graph?.status!=="ready"){p.report("info",n+": select objects in an authored native document.");return;}
        const old=isolation.current,owned=old?.owner===start.owner&&old.documentId===start.view.documentId?old.hidden:[];
        const plan=n==="LayIso"?planExactLayerIsolationV2(graph,p.selection()??[],owned):
          {owned:[],changes:planExactLayerReleaseV2(graph,owned)};
        if(!plan){p.report("info",n+": select objects on the layers to keep visible.");return;}
        if(!plan.changes.length){isolation.current=plan.owned.length?{owner:start.owner,documentId:start.view.documentId,hidden:plan.owned}:null;
          p.report("info",n+": layer visibility already matches.");return;}
        const done=await runExactDocumentEditV2(p,start.view,[],[],()=>({edit:{kind:"layer",edit:plan.changes}}),"forbid");
        if(done.kind==="published"||done.kind==="unchanged")isolation.current=plan.owned.length?{owner:start.owner,documentId:start.view.documentId,hidden:plan.owned}:null;
        report(n,done);
      };
      if(n==="LayUniso"||selected?.length)await apply();
      else {
        const mode:InteractiveSessionState={commandName:n,stepIndex:0,options:{__selecting:"Yes"},selectedTargetIds:[],pickedPoints:[],
          prompt:"LayIso: select objects on the layers to keep visible, then press Enter.",pickConstraint:{kind:"cplane"},canFinishWithEnter:true,
          exactTransformPostSelect:()=>current()&&p.sessionState()===mode,
          exactDocumentFinish(){if(!current()||p.sessionState()!==mode||!p.selection()?.length)return;p.present(null);void apply();}};
        p.present(mode);
      }
      return true;
    }
    if(n==="Group"||n==="Ungroup"){
      const apply=async()=>{
        if(!current())return;
        const ids=p.selection()??[];
        const done=await runExactDocumentEditV2(p,start.view,ids,[],ctx=>{
          const plan=prepareExactGroupEditV2(n,ctx.graph,ctx.objectIds,parsed.options);
          return plan.kind==="ready"?{edit:plan.edit}:{error:plan.reason};
        });
        report(n,done);
      };
      if(selected?.length||p.hasSubSelection())await apply();
      else {
        const mode:InteractiveSessionState={commandName:n,stepIndex:0,options:{__selecting:"Yes"},selectedTargetIds:[],pickedPoints:[],
          prompt:n+": select exact objects, then press Enter.",pickConstraint:{kind:"cplane"},canFinishWithEnter:true,
          exactTransformPostSelect:()=>current()&&p.sessionState()===mode,
          exactDocumentFinish(){
            if(!current()||p.sessionState()!==mode)return;
            if(!p.selection()?.length){p.report("info",n+": select whole objects first.");return;}
            p.present(null);void apply();
          }};
        p.present(mode);
      }
      return true;
    }

    if(!isExactPropertyCommandV2(n))return false;
    const raw=parsed.rawArgs;
    const activeLayer=p.readLayer();
    const name=n==="ChangeLayer"?exactPropertyLayerNameV2(raw):n==="ChangeToCurrentLayer"?activeLayer:undefined;
    const needsSelection=n==="Hide"||n==="Lock"||n==="ChangeLayer"||n==="ChangeToCurrentLayer";
    const applyProperties=async(protectedIds?:readonly string[],targetRaw=raw)=>{
      if(!current())return;
      const wanted=n==="ChangeLayer"?exactPropertyLayerNameV2(targetRaw):name;
      const layers=wanted&&p.layerExists(wanted)?[wanted]:[];
      const ids=needsSelection?p.selection()??[]:[];
      if(needsSelection&&!ids.length){
        p.report("info",n+": select whole objects first. No state changed.");return;
      }
      const done=await runExactDocumentEditV2(p,start.view,ids,layers,ctx=>
        prepareExactPropertiesV2(n,targetRaw,{graph:ctx.graph,selectedIds:ctx.objectIds,activeLayer,protectedIds}));
      report(n,done);
    };
    const acceptProperties=()=>{
      if(n==="ChangeLayer"&&!raw.trim()){
        const targets=p.selection();
        const prompt:InteractiveSessionState={commandName:n,stepIndex:0,options:{},selectedTargetIds:[],pickedPoints:[],
          prompt:"ChangeLayer: type the target layer name.",pickConstraint:{kind:"cplane"},canFinishWithEnter:false,
          exactDocumentText(value){
            if(!current()||p.sessionState()!==prompt)return true;
            if(!value.trim())return true;
            const live=p.selection();
            p.present(null);
            if(!targets?.length||live?.length!==targets.length||!targets.every((id,i)=>live[i]===id)){
              p.report("info","ChangeLayer: selection changed. No state changed.");return true;
            }
            void applyProperties(undefined,value);return true;
          }};
        p.present(prompt);
      }else void applyProperties();
    };
    if(n==="ShowSelected"||n==="UnlockSelected"){
      if(raw.trim())p.report("info",n+": select the previewed objects in the viewport.");
      else startExactProtectedPropertyPickV2(n,start.view,{...common,apply:ids=>void applyProperties(ids)});
    }else if(needsSelection&&!selected?.length&&!p.hasSubSelection()){
      startExactPropertyPostSelectV2(n,{...common,hasSelection:()=>!!p.selection()?.length,apply:acceptProperties});
    }else acceptProperties();
    return true;
  }
  const hasExplodableOrganization=()=>{
    const view=p.view(),ids=p.selection()??[],graph=view?.documentGraph;
    if(graph?.status!=="ready")return false;
    if(!ids.length)return graph.instances.some(i=>i.owner.kind==="model")||graph.groups.length>0;
    const objects=ids.map(id=>graph.objects.find(o=>o.owner.kind==="model"&&o.entityId===id)?.id??id);
    return ids.some(id=>graph.instances.some(i=>i.id===id&&i.owner.kind==="model"))||prepareExactGroupEditV2("Ungroup",graph,objects).kind==="ready";
  };
  return {run,hasExplodableOrganization,startBlockEdit:(picked:ExactBlockOccurrencePickV2)=>{if(viewportInteractionProfile()==="sketchup"){
      p.startPencil(picked.instanceId);
    }else block.start("BlockEdit",undefined,picked);
    return true;}};
}
