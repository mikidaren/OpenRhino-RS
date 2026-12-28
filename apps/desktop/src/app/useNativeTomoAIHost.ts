import {invoke} from "@tauri-apps/api/core";
import {useEffect,useMemo,useRef,useState,useSyncExternalStore} from "react";
import type {DwgReferenceSet,DwgReferenceImage,DwgReferenceRoi,DwgReferenceComparison} from "../components/NativeDwgReferenceInspector";
import type {GoCatalog} from "../components/NativeTomoAIModelChoices";
import {attachmentReference} from "./nativeTomoAiAttachments";
import {transferLocalAttachment} from "./nativeTomoAiAttachmentTransfer";
import type {NativeDwgReferenceProgress} from "../viewport/nativeDwgReferenceProgress";
import {validateDwgOverlay,type NativeDwgOverlay} from "../viewport/nativeDwgReferenceOverlay";
import type {AgentAttachment,AgentRunStatus,NativeTomoAIHost,SourceContinuationStatus,RetainedFloorReviewInspection,RetainedFloorReviewResult} from "../components/NativeTomoAIPanel";
import type {TomoAiApplySource} from "../api/kernelSessionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {prepareNativeTomoAiGhostV2,type NativeTomoAiViewportPreview} from "./nativeTomoAiViewportPreviewV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {createNativeTomoAiStageDelivery} from "./nativeTomoAiStageDeliveryV2";
import {clearStaleNativeTomoAiInspection,closeNativeTomoAiInspection,nativeTomoAiSourceMatchesV2,openNativeTomoAiInspection} from "./nativeTomoAiInspectionV2";

type Selection=ReturnType<typeof createExactInteractionSelectionV2>;
type DesktopConfig={configured:boolean;dwgReferenceSetAvailable?:boolean;dwgReferenceRoiAvailable?:boolean;dwgReferenceCompareAvailable?:boolean;goCatalogAvailable?:boolean;models?:string[];professionalAvailable?:boolean;dwgArchitectureAvailable?:boolean;dwgProfessionalAvailable?:boolean;sourceContinuationAvailable?:boolean;retainedFloorReviewAvailable?:boolean;maxTimeSeconds?:number;defaultTaskSeconds?:number;maxOutputTokens?:number;defaultOutputTokens?:number;maxReviewRounds?:number;defaultReviewRounds?:number;builderOutputLimit?:number;supervisorOutputLimit?:number;builderOutputLimitBasis?:string;builderContextCompactionTokens?:number;selectedEditSupported?:boolean;builder?:string|null;supervisor?:string|null;currentDocumentApplySupported:boolean;message?:string};
function selectionIds(view:KernelReadProjectionV2|undefined|null,picks:Selection):string[]{
  const pick=picks.get();
  if(!view||pick.view!==view)return [];
  return [...new Set([...(pick.body?.intent==="body"?[pick.body.pick.bodyId]:[]),
    ...(pick.curve?[pick.curve.entityId]:[]),...(pick.group?.bodies.map(p=>p.bodyId)??[]),
    ...(pick.group?.curves.map(p=>p.entityId)??[]),...(pick.group?.points?.map(p=>p.entityId)??[])])];
}
function selectedLooseBody(view:KernelReadProjectionV2|undefined|null,picks:Selection):boolean{
  const ids=selectionIds(view,picks),id=ids[0];
  return !!view&&ids.length===1&&view.caches.some(c=>c.bodyId===id)&&view.documentGraph?.status!=="unavailable"&&
    !(view.documentGraph?.status==="ready"&&view.documentGraph.objects.some(o=>o.entityId===id));
}
function kind(name:string):"image"|"pdf"|"dwg"|"dxf"|undefined{
  const extension=name.toLowerCase().split(".").pop();
  if(extension==="pdf"||extension==="dwg"||extension==="dxf")return extension;
  if(extension&&["png","jpeg","jpg","webp","gif"].includes(extension))return "image";
}
export function useNativeTomoAIHost(isTauri:boolean,read:()=>KernelReadProjectionV2|undefined|null,picks:Selection,ensureBlank:()=>Promise<void>,applyNative:(id:string,source:TomoAiApplySource)=>Promise<void>,readPlaneVersion:()=>number){
  const runSources=useRef(new Map<string,TomoAiApplySource>()),inspectionId=useRef<string>();
  const stageDelivery=useMemo(createNativeTomoAiStageDelivery,[]);
  const currentView=read();
  useEffect(()=>{clearStaleNativeTomoAiInspection(currentView);},[currentView]);
  useEffect(()=>()=>{stageDelivery.retire();if(inspectionId.current)closeNativeTomoAiInspection(inspectionId.current);},[stageDelivery]);
  useSyncExternalStore(picks.subscribe,()=>picks.version);
  const sourceMatches=(id:string)=>{const view=read();return nativeTomoAiSourceMatchesV2(runSources.current.get(id),view,()=>selectionIds(view,picks));};
  const checkSource=(id:string,status:AgentRunStatus)=>{
    const view=read(),source=runSources.current.get(id),matches=sourceMatches(id)&&!status.sourceConflict;
    if((status.state==="running"||status.state==="preview")&&status.nativeStatus!=="cancellation_requested"&&matches&&view&&source?.selectionVersion===undefined){
      inspectionId.current=id;openNativeTomoAiInspection(id,view);
    }else closeNativeTomoAiInspection(id);
    return status.state==="completed"||status.state==="cancelled"?status:
      {...status,sourceConflict:!matches,applyAvailable:!!status.applyAvailable&&matches};
  };
  const [config,setConfig]=useState<DesktopConfig>();
  useEffect(()=>{if(!isTauri)return;let active=true;void invoke<DesktopConfig>("tomoai_desktop_config").then(c=>{if(active)setConfig(c);},()=>{});return()=>{active=false;};},[isTauri]);
  const host=useMemo<NativeTomoAIHost|undefined>(()=>!isTauri||!config?.configured?undefined:{
    readDwgReferenceProgress:(attachmentId:string)=>invoke<NativeDwgReferenceProgress|null>("tomoai_desktop_read_reference_progress",{attachmentId}),
    async readDwgOverlay(attachment:AgentAttachment){if(!attachment.sha256)throw Error("Native attachment pin unavailable");return validateDwgOverlay(await invoke<NativeDwgOverlay>("tomoai_desktop_read_dwg_overlay",{attachmentId:attachment.id}),attachment.id,attachment.sha256);},
    copyDwgLayer:(attachment,layer)=>invoke("tomoai_desktop_copy_dwg_layer",{attachmentId:attachment.id,layer,units:attachment.units??null}),
    ...(config.dwgReferenceCompareAvailable?{compareDwgReferenceSheets:(setId:string,firstSheetId:string,secondSheetId:string)=>invoke<DwgReferenceComparison>("tomoai_desktop_compare_dwg_reference_sheets",{setId,firstSheetId,secondSheetId})}:{}),
    ...(config.dwgReferenceRoiAvailable?{projectDwgReferenceRoi:(setId:string,parentSheetId:string,regionXY:[number,number,number,number])=>invoke<DwgReferenceRoi>("tomoai_desktop_inspect_dwg_reference_roi",{setId,parentSheetId,regionXy:regionXY})}:{}),
    ...(config.dwgReferenceSetAvailable?{inspectDwgReference:(attachmentId:string,units?:string)=>invoke<DwgReferenceSet>("tomoai_desktop_inspect_dwg_reference",{attachmentId,units:units??null}),readDwgReferenceImage:(setId:string,sheetId:string)=>invoke<DwgReferenceImage>("tomoai_desktop_inspect_dwg_reference_image",{setId,sheetId})}:{}),
    ...(config.goCatalogAvailable?{modelCatalog:()=>invoke<GoCatalog>("tomoai_desktop_model_catalog")} : {}),
    sourceMatches,models:config.models,defaultBuilder:config.builder??undefined,defaultSupervisor:config.supervisor??undefined,professionalAvailable:config.professionalAvailable,dwgArchitectureAvailable:config.dwgArchitectureAvailable===true,dwgProfessionalAvailable:config.dwgProfessionalAvailable===true,budgetPolicy:{maxTimeSeconds:config.maxTimeSeconds,defaultTaskSeconds:config.defaultTaskSeconds,maxOutputTokens:config.maxOutputTokens,defaultOutputTokens:config.defaultOutputTokens,maxReviewRounds:config.maxReviewRounds,defaultReviewRounds:config.defaultReviewRounds,builderOutputLimit:config.builderOutputLimit,supervisorOutputLimit:config.supervisorOutputLimit,builderOutputLimitBasis:config.builderOutputLimitBasis,builderContextCompactionTokens:config.builderContextCompactionTokens},selectionAvailable:config.selectedEditSupported===true,selectedLooseBody:selectedLooseBody(read(),picks),
    ...(config.retainedFloorReviewAvailable?{inspectRetainedFloor:(priorRunId?:string)=>invoke<RetainedFloorReviewInspection>("tomoai_desktop_inspect_retained_floor",{priorRunId:priorRunId??null}),reviewRetainedFloor:(priorRunId:string,selectedReviewer:string)=>invoke<RetainedFloorReviewResult>("tomoai_desktop_review_retained_floor",{priorRunId,selectedReviewer,allowReview:true})}:{}),
    ...(config.sourceContinuationAvailable?{
      inspectContinuation:(priorRunId?:string)=>invoke<SourceContinuationStatus>("tomoai_desktop_inspect_continuation",{priorRunId:priorRunId??null}),
      async continueSource(priorRunId:string){
        if(!read())await ensureBlank();const view=read();if(!view)throw Error("No current native document");
        const source:TomoAiApplySource={documentId:view.documentId,revision:view.revision,selectionIds:[]};
        const status=await invoke<AgentRunStatus>("tomoai_desktop_continue_source",{priorRunId,source,allowContinue:true});
        runSources.current.set(status.id,source);return checkSource(status.id,status);
      },
    }:{}),
    async start({prompt,settings:{grants,...settings},attachments}){
      if(!read())await ensureBlank();
      const view=read();
      if(!view)throw new Error("No current native document");
      if(settings.scope==="selection"&&(!config.selectedEditSupported||!selectedLooseBody(view,picks)))throw Error("Select one loose native body for a Quick edit");
      const source:TomoAiApplySource={documentId:view.documentId,revision:view.revision,selectionIds:settings.scope==="selection"?selectionIds(view,picks):[],...(settings.scope==="selection"?{selectionVersion:picks.version,planeVersion:readPlaneVersion()}:{})};
      const status=await invoke<AgentRunStatus>("tomoai_desktop_start",{request:{prompt,settings:{...settings,timeSeconds:settings.timeSeconds??config.defaultTaskSeconds??1800,iterations:settings.iterations??config.defaultReviewRounds??8,...(config.maxOutputTokens!=null?{maxOutputTokens:settings.maxOutputTokens??config.defaultOutputTokens??config.maxOutputTokens}:{}),builder:settings.builder||config.builder||"",supervisor:settings.supervisor||config.supervisor||""},attachments:attachments.map(attachmentReference),grants,source}});
      runSources.current.set(status.id,source);return checkSource(status.id,status);
    },
    poll:async id=>checkSource(id,await invoke<AgentRunStatus>("tomoai_desktop_status",{id})),
    cancel:async id=>{const status=await invoke<AgentRunStatus>("tomoai_desktop_cancel",{id});closeNativeTomoAiInspection(id);stageDelivery.retire();return status;},
    discard:async id=>{await invoke("tomoai_desktop_discard",{id});runSources.current.delete(id);closeNativeTomoAiInspection(id);stageDelivery.retire();return {id,state:"cancelled",message:"Draft discarded; no project changes."};},
    ...(config.currentDocumentApplySupported?{apply:async(id:string)=>{const view=read();if(!view||checkSource(id,{id,state:"preview",message:""}).sourceConflict)throw Error("Current source changed");const source=runSources.current.get(id)!;await applyNative(id,source);closeNativeTomoAiInspection(id);stageDelivery.retire();return {id,state:"completed",nativeRevision:source.revision+1,message:source.selectionVersion===undefined?"Native append published to current project.":"Native selected edit published to current project."};}}:{}),
    async dropAttachments(files){
      const candidates=files.map(file=>{
        const type=kind(file.name);
        if(!type)throw new Error("File format not supported by the TOMOAI host");
        if(file.size<=0)throw new Error("Selected file is empty");
        return {file,type};
      });
      const handles:AgentAttachment[]=[];
      try{for(const {file,type} of candidates)handles.push(await transferLocalAttachment(file,type,request=>invoke("tomoai_desktop_attachment_transfer",{request})));}
      catch(error){for(const handle of handles)await invoke("tomoai_desktop_forget_attachment",{id:handle.id}).catch(()=>{});throw error;}
      return handles;
    },
    forgetAttachment:id=>invoke("tomoai_desktop_forget_attachment",{id}),
    async stageViewport(id,sequence,previewSha256,signal){
      const source=runSources.current.get(id);
      if(!source||!sourceMatches(id)||source.selectionVersion!==undefined)return;
      const stage=await stageDelivery.load({runId:id,sequence,previewSha256,source:{documentId:source.documentId,revision:source.revision}},signal);
      return !signal.aborted&&sourceMatches(id)?stage:undefined;
    },
    async progressPreview(id,sha256){const result=await invoke<{pngBase64:string;sha256:string}>("tomoai_desktop_progress_preview",{id,sha256});return {sha256:result.sha256,image:"data:image/png;base64,"+result.pngBase64};},
    async preview(id){
      const result=await invoke<{pngBase64:string|null;sha256:string|null;mime:"image/png"|null;applyAvailable:boolean;applyMessage:string;projectWriteAuthorized:false;viewportPreview?:NativeTomoAiViewportPreview|null;viewportMessage?:string|null}>("tomoai_desktop_preview",{id});
      const status=await invoke<AgentRunStatus>("tomoai_desktop_status",{id});
      const view=read();const viewportPreview=view&&sourceMatches(id)&&result.viewportPreview?prepareNativeTomoAiGhostV2(view,result.viewportPreview,runSources.current.get(id)?.selectionVersion!==undefined?runSources.current.get(id)?.selectionIds:undefined):undefined;
      return checkSource(id,{...status,viewportPreview,viewportMessage:result.viewportMessage??(result.viewportPreview&&!viewportPreview?"Viewport projection unavailable for the current source.":undefined),applyAvailable:result.applyAvailable,applyMessage:result.applyMessage,previewImage:result.pngBase64?"data:image/png;base64,"+result.pngBase64:undefined});
    }
  },[isTauri,config,read,picks,ensureBlank,applyNative,readPlaneVersion,picks.version,stageDelivery]);
  return {host,message:config?.message,selectedCount:selectionIds(read(),picks).length};
}
