import {invoke} from "@tauri-apps/api/core";
import {useEffect,useMemo,useRef,useState,useSyncExternalStore} from "react";
import type {DwgReferenceSet,DwgReferenceImage,DwgReferenceRoi,DwgReferenceComparison} from "../components/NativeDwgReferenceInspector";
import type {GoCatalog} from "../components/NativeTomoAIModelChoices";
import {attachmentReference} from "./nativeTomoAiAttachments";
import {transferLocalAttachment} from "./nativeTomoAiAttachmentTransfer";
import type {NativeDwgReferenceProgress} from "../viewport/nativeDwgReferenceProgress";
import {validateDwgOverlay,type NativeDwgOverlay} from "../viewport/nativeDwgReferenceOverlay";
import type {AgentAttachment,AgentRunStatus,NativeTomoAIHost,SourceContinuationStatus,RetainedFloorReviewInspection,RetainedFloorReviewResult} from "../components/NativeTomoAIPanel";
import {extractReviewRows,reviewRoots,type NativeAppendReview,type ReviewRoots} from "./nativeTomoAiRootReview";
import type {TomoAiApplySource} from "../api/kernelSessionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {prepareNativeTomoAiGhostV2,type NativeTomoAiViewportPreview} from "./nativeTomoAiViewportPreviewV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {createNativeTomoAiStageDelivery} from "./nativeTomoAiStageDeliveryV2";
import {nativeTomoAiReviewEvidence} from "../viewport/nativeTomoAiReviewEvidence";
import {clearStaleNativeTomoAiInspection,closeNativeTomoAiInspection,nativeTomoAiSourceMatchesV2,openNativeTomoAiInspection} from "./nativeTomoAiInspectionV2";

type Selection=ReturnType<typeof createExactInteractionSelectionV2>;
type StartRequest=Parameters<NativeTomoAIHost["start"]>[0];
type DxfCaseRequest={architectureId:string;structureId:string;sharedUnits?:"mm"|"cm"|"m";allowLocalFallback:boolean};
type NativeHostWithDxfCase=NativeTomoAIHost&{startDxfCase(request:StartRequest&{case:DxfCaseRequest}):Promise<AgentRunStatus>};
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
  const runSources=useRef(new Map<string,TomoAiApplySource>()),inspectionId=useRef<string>(),evidenceRun=useRef<string>();
  const pollEpoch=useRef(0);
  const reviews=useRef(new Map<string,{review:NativeAppendReview;source:TomoAiApplySource;acked:boolean}>());
  const stageDelivery=useMemo(createNativeTomoAiStageDelivery,[]);
  const currentView=read();
  useEffect(()=>{clearStaleNativeTomoAiInspection(currentView);nativeTomoAiReviewEvidence.clearStale(currentView);},[currentView]);
  useEffect(()=>()=>{stageDelivery.retire();if(inspectionId.current)closeNativeTomoAiInspection(inspectionId.current);if(evidenceRun.current)nativeTomoAiReviewEvidence.clear(evidenceRun.current);evidenceRun.current=undefined;},[stageDelivery]);
  useSyncExternalStore(picks.subscribe,()=>picks.version);
  // Read-only inspection can change pick/plane generations without writing
  // geometry. Whole-project reviews bind the original document/revision only.
  // Selection edits bind the actual original target set, not viewport churn.
  const sourceMatches=(id:string)=>{const view=read();return nativeTomoAiSourceMatchesV2(runSources.current.get(id),view,()=>selectionIds(view,picks));};
  useEffect(()=>{
    if(evidenceRun.current&&!sourceMatches(evidenceRun.current))nativeTomoAiReviewEvidence.clear(evidenceRun.current);
    for(const [id,r] of reviews.current){
      if(sourceMatches(id))continue;
      r.acked=false;
      if(r.review.roots.rootObjectIds.length||r.review.roots.rootInstanceIds.length){
        const roots={rootObjectIds:[],rootInstanceIds:[]};
        r.review={...r.review,roots};
        void invoke("tomoai_desktop_preview",{id,review:{reviewId:r.review.id,source:r.source,roots}}).catch(()=>{});
      }
    }
  },[currentView,picks.version]);
  const checkSource=(id:string,status:AgentRunStatus)=>{
    const view=read(),source=runSources.current.get(id),matches=sourceMatches(id)&&!status.sourceConflict;
    if((status.state==="running"||status.state==="preview")&&status.nativeStatus!=="cancellation_requested"&&matches&&view&&source?.selectionVersion===undefined){
      inspectionId.current=id;openNativeTomoAiInspection(id,view);
    }else closeNativeTomoAiInspection(id);
    if(evidenceRun.current===id){
      if(matches&&view&&status.nativeStatus!=="cancellation_requested"&&["running","preview","failed","conflict"].includes(status.state))
        nativeTomoAiReviewEvidence.publish(id,view,status.designConfirmationNotices);
      else nativeTomoAiReviewEvidence.clear(id);
    }
    return status.state==="completed"||status.state==="cancelled"?status:
      {...status,sourceConflict:!matches,applyAvailable:!!status.applyAvailable&&matches&&(reviews.current.get(id)?.acked??true)};
  };
  const [config,setConfig]=useState<DesktopConfig>();
  useEffect(()=>{if(!isTauri)return;let active=true;void invoke<DesktopConfig>("tomoai_desktop_config").then(c=>{if(active)setConfig(c);},()=>{});return()=>{active=false;};},[isTauri]);
  const startRun=async(config:DesktopConfig,{prompt,settings:{grants,...settings},attachments}:StartRequest,dxfCase?:DxfCaseRequest)=>{
    if(!read())await ensureBlank();
    const view=read();
    if(!view)throw new Error("No current native document");
    const scope=dxfCase?"project":settings.scope;
    if(scope==="selection"&&(!config.selectedEditSupported||!selectedLooseBody(view,picks)))throw Error("Select one loose native body for a Quick edit");
    const source:TomoAiApplySource={documentId:view.documentId,revision:view.revision,selectionIds:scope==="selection"?selectionIds(view,picks):[],...(scope==="selection"?{selectionVersion:picks.version,planeVersion:readPlaneVersion()}:{})};
    // Paired drawings use one shared unit assumption, not the single-file card options.
    const references=dxfCase?attachments.map(({id,name,kind})=>({id,name,kind})):attachments.map(attachmentReference);
    const start={prompt,settings:{...settings,scope,timeSeconds:settings.timeSeconds??config.defaultTaskSeconds??1800,iterations:settings.iterations??config.defaultReviewRounds??8,...(config.maxOutputTokens!=null?{maxOutputTokens:settings.maxOutputTokens??config.defaultOutputTokens??config.maxOutputTokens}:{}),builder:settings.builder||config.builder||"",supervisor:settings.supervisor||config.supervisor||""},attachments:references,grants,source};
    const status=dxfCase
      ?await invoke<AgentRunStatus>("tomoai_desktop_start_dxf_case",{request:{start,architectureId:dxfCase.architectureId,structureId:dxfCase.structureId,sharedUnits:dxfCase.sharedUnits,allowLocalFallback:dxfCase.allowLocalFallback}})
      :await invoke<AgentRunStatus>("tomoai_desktop_start",{request:start});
    runSources.current.set(status.id,source);evidenceRun.current=status.id;return checkSource(status.id,status);
  };
  const host=useMemo<NativeHostWithDxfCase|undefined>(()=>!isTauri||!config?.configured?undefined:{
    readDwgReferenceProgress:(attachmentId:string)=>invoke<NativeDwgReferenceProgress|null>("tomoai_desktop_read_reference_progress",{attachmentId}),
    async readDwgOverlay(attachment:AgentAttachment){if(!attachment.sha256)throw Error("Native attachment pin unavailable");return validateDwgOverlay(await invoke<NativeDwgOverlay>("tomoai_desktop_read_dwg_overlay",{attachmentId:attachment.id}),attachment.id,attachment.sha256,attachment.kind==="dxf"?"dxf":"dwg");},
    copyDwgLayer:(attachment,layer)=>invoke("tomoai_desktop_copy_dwg_layer",{attachmentId:attachment.id,layer,units:attachment.units??null}),
    ...(config.dwgReferenceCompareAvailable?{compareDwgReferenceSheets:(setId:string,firstSheetId:string,secondSheetId:string)=>invoke<DwgReferenceComparison>("tomoai_desktop_compare_dwg_reference_sheets",{setId,firstSheetId,secondSheetId})}:{}),
    ...(config.dwgReferenceRoiAvailable?{projectDwgReferenceRoi:(setId:string,parentSheetId:string,regionXY:[number,number,number,number])=>invoke<DwgReferenceRoi>("tomoai_desktop_inspect_dwg_reference_roi",{setId,parentSheetId,regionXy:regionXY})}:{}),
    ...(config.dwgReferenceSetAvailable?{inspectDwgReference:(attachmentId:string,units?:string)=>invoke<DwgReferenceSet>("tomoai_desktop_inspect_dwg_reference",{attachmentId,units:units??null}),readDwgReferenceImage:(setId:string,sheetId:string)=>invoke<DwgReferenceImage>("tomoai_desktop_inspect_dwg_reference_image",{setId,sheetId})}:{}),
    ...(config.goCatalogAvailable?{modelCatalog:()=>invoke<GoCatalog>("tomoai_desktop_model_catalog")} : {}),
    sourceMatches,
    locateConflict(id,marker){const view=read();return !!view&&sourceMatches(id)&&nativeTomoAiReviewEvidence.locate(id,view,marker);},
    models:config.models,defaultBuilder:config.builder??undefined,defaultSupervisor:config.supervisor??undefined,professionalAvailable:config.professionalAvailable,dwgArchitectureAvailable:config.dwgArchitectureAvailable===true,dwgProfessionalAvailable:config.dwgProfessionalAvailable===true,budgetPolicy:{maxTimeSeconds:config.maxTimeSeconds,defaultTaskSeconds:config.defaultTaskSeconds,maxOutputTokens:config.maxOutputTokens,defaultOutputTokens:config.defaultOutputTokens,maxReviewRounds:config.maxReviewRounds,defaultReviewRounds:config.defaultReviewRounds,builderOutputLimit:config.builderOutputLimit,supervisorOutputLimit:config.supervisorOutputLimit,builderOutputLimitBasis:config.builderOutputLimitBasis,builderContextCompactionTokens:config.builderContextCompactionTokens},selectionAvailable:config.selectedEditSupported===true,selectedLooseBody:selectedLooseBody(read(),picks),
    ...(config.retainedFloorReviewAvailable?{inspectRetainedFloor:(priorRunId?:string)=>invoke<RetainedFloorReviewInspection>("tomoai_desktop_inspect_retained_floor",{priorRunId:priorRunId??null}),reviewRetainedFloor:(priorRunId:string,selectedReviewer:string)=>invoke<RetainedFloorReviewResult>("tomoai_desktop_review_retained_floor",{priorRunId,selectedReviewer,allowReview:true})}:{}),
    ...(config.sourceContinuationAvailable?{
      inspectContinuation:(priorRunId?:string)=>invoke<SourceContinuationStatus>("tomoai_desktop_inspect_continuation",{priorRunId:priorRunId??null}),
      async continueSource(priorRunId:string){
        if(!read())await ensureBlank();const view=read();if(!view)throw Error("No current native document");
        const source:TomoAiApplySource={documentId:view.documentId,revision:view.revision,selectionIds:[]};
        const status=await invoke<AgentRunStatus>("tomoai_desktop_continue_source",{priorRunId,source,allowContinue:true});
        runSources.current.set(status.id,source);evidenceRun.current=status.id;return checkSource(status.id,status);
      },
    }:{}),
    start:request=>startRun(config,request),
    startDxfCase:({case:dxfCase,...request})=>startRun(config,request,dxfCase),
    poll:async id=>{
      const epoch=pollEpoch.current;
      const status=await invoke<AgentRunStatus>("tomoai_desktop_status",{id});
      // Late replies must not re-open the inspection mask after cancellation.
      return epoch===pollEpoch.current?checkSource(id,status):status;
    },
    cancel:async id=>{pollEpoch.current++;nativeTomoAiReviewEvidence.clear(id);if(evidenceRun.current===id)evidenceRun.current=undefined;reviews.current.delete(id);const status=await invoke<AgentRunStatus>("tomoai_desktop_cancel",{id});closeNativeTomoAiInspection(id);stageDelivery.retire();return status;},
    discard:async id=>{pollEpoch.current++;nativeTomoAiReviewEvidence.clear(id);if(evidenceRun.current===id)evidenceRun.current=undefined;await invoke("tomoai_desktop_discard",{id});runSources.current.delete(id);reviews.current.delete(id);closeNativeTomoAiInspection(id);stageDelivery.retire();return {id,state:"cancelled",message:"Draft discarded; no project changes."};},
    ...(config.currentDocumentApplySupported?{apply:async(id:string)=>{const view=read();if(!view||checkSource(id,{id,state:"preview",message:""}).sourceConflict)throw Error("Current source changed");const r=reviews.current.get(id);const source=r?.source??runSources.current.get(id)!;
      if(source.selectionVersion===undefined&&!r||r&&!r.acked)throw Error("Review the rendered native selection before Apply");
      await applyNative(r?.review.id??id,source);nativeTomoAiReviewEvidence.clear(id);if(evidenceRun.current===id)evidenceRun.current=undefined;reviews.current.delete(id);closeNativeTomoAiInspection(id);stageDelivery.retire();return {id,state:"completed",nativeRevision:source.revision+1,message:r?"Native append published to current project.":"Native selected edit published to current project."};}}:{}),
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
    async acknowledgeReview(id,reviewId){
      const r=reviews.current.get(id);if(!r||r.review.id!==reviewId||!sourceMatches(id))return false;
      const answer=await invoke<{reviewId:string;applyAvailable:boolean}>("tomoai_desktop_preview",{id,review:{reviewId,source:r.source,painted:true}});
      if(reviews.current.get(id)!==r||!sourceMatches(id)||answer.reviewId!==reviewId)return false;
      return r.acked=answer.applyAvailable===true;
    },
    async preview(id,roots?:ReviewRoots){
      const original=runSources.current.get(id),prior=reviews.current.get(id);
      if(!original||!sourceMatches(id))throw Error("Current source changed");
      const append=original.selectionVersion===undefined;
      const source=original; // Preserve the native run pin through every review/paint/Apply.
      if(prior)prior.acked=false;
      if(roots&&!prior)throw Error("Native root review unavailable");
      const result=await invoke<{pngBase64?:string|null;sha256?:string|null;mime?:"image/png"|null;applyAvailable:boolean;applyMessage:string;projectWriteAuthorized:false;reviewId?:string;viewportPreview?:NativeTomoAiViewportPreview|null;viewportMessage?:string|null}>("tomoai_desktop_preview",{id,review:append?{source,...(roots?{reviewId:prior?.review.id,roots}:{})}:null});
      let appendReview:NativeAppendReview|undefined;
      if(append&&result.reviewId){
        if(roots){
          const same=(a:readonly string[],b:readonly string[])=>a.length===b.length&&new Set(a).size===a.length&&a.every(x=>b.includes(x));
          if((roots.rootObjectIds.length+roots.rootInstanceIds.length)>0&&(!result.viewportPreview||
            !same(result.viewportPreview.addedRootObjectIds,roots.rootObjectIds)||!same(result.viewportPreview.addedRootInstanceIds,roots.rootInstanceIds)))throw Error("Native preview roots differ from the checked selection");
        }
        const rows=roots?prior!.review.rows:result.viewportPreview?extractReviewRows(result.viewportPreview):[];
        if(rows.length){
          appendReview={id:result.reviewId,rows,roots:roots??reviewRoots(rows,()=>true)};
          reviews.current.set(id,{review:appendReview,source,acked:false});
          if(!sourceMatches(id))void invoke("tomoai_desktop_preview",{id,review:{reviewId:result.reviewId,source,roots:{rootObjectIds:[],rootInstanceIds:[]}}}).catch(()=>{});
        }
      }
      const status=await invoke<AgentRunStatus>("tomoai_desktop_status",{id});
      const view=read();const viewportPreview=view&&sourceMatches(id)&&result.viewportPreview?prepareNativeTomoAiGhostV2(view,result.viewportPreview,runSources.current.get(id)?.selectionVersion!==undefined?runSources.current.get(id)?.selectionIds:undefined):undefined;
      return checkSource(id,{...status,appendReview,viewportPreview,viewportMessage:result.viewportMessage??(result.viewportPreview&&!viewportPreview?"Viewport projection unavailable for the current source.":undefined),applyAvailable:result.applyAvailable,applyMessage:result.applyMessage,previewImage:!roots&&result.pngBase64?"data:image/png;base64,"+result.pngBase64:undefined});
    }
  },[isTauri,config,read,picks,ensureBlank,applyNative,readPlaneVersion,picks.version,stageDelivery]);
  return {host,message:config?.message,selectedCount:selectionIds(read(),picks).length};
}
