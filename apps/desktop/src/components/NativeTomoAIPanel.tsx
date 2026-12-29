import {NativeTomoAIRootReview} from "./NativeTomoAIRootReview";
import {reviewRoots,selectedReviewRoot,type NativeAppendReview,type ReviewRoots,type ReviewRoot} from "../app/nativeTomoAiRootReview";
import {openNativeReviewPicking} from "../viewport/nativeTomoAiReviewPicking";
import {NativeCadFloorOverlayBinding} from "./NativeCadFloorOverlayBinding";
import {NativeFloorUnderlayList} from "./NativeDwgFloorBinding";
import type {FloorUnderlayPort} from "../app/useDwgFloorUnderlays";
import {applyDrawingReferenceProgress,type NativeDwgReferenceProgress} from "../viewport/nativeDwgReferenceProgress";
import type { NativeDwgOverlay,NativeDwgOverlayView,NativeDwgRegion } from "../viewport/nativeDwgReferenceOverlay";
import {useEffect, useMemo, useRef, useState} from "react";
import {drawingProblem,initializeAttachment,type AgentAttachment,type AttachmentOptions} from "../app/nativeTomoAiAttachments";
import {NativeDwgSourceTools,NativeDwgSourceWarning,type DwgEditableCopy} from "./NativeDwgSourceTools";
import {NativeDwgReferenceInspector,type DwgReferenceSet,type DwgReferenceImage,type DwgReferenceRoi,type DwgReferenceComparison} from "./NativeDwgReferenceInspector";
import {NativeTomoAIAttachmentCard,attachmentProblemMessage} from "./NativeTomoAIAttachmentCard";
import type {NativeBatchGhostV2} from "../viewport/nativeBatchGhostV2";
import {stageGhost,stageTint,type StageGhost} from "../app/nativeTomoAiStageProjectionV2";
import type {AppLanguage} from "../i18n";
import "./NativeTomoAIPanel.css";
import {RetainedFloorReviewCard,retainedReviewerOptions} from "./RetainedFloorReviewCard";
import {NativeTomoAIModelChoices,goRoleModel,type GoCatalog} from "./NativeTomoAIModelChoices";
import {NativeTomoAIBudgetSettings,type AgentBudget,type NativeTomoAIBudgetPolicy} from "./NativeTomoAIBudgetSettings";
import type {ConflictMarker} from "../viewport/nativeReviewConflictOverlay";
import {NativeTomoAIDesignNotices,type DesignConfirmationNotice} from './NativeTomoAIDesignNotices';
import {NativeTomoAIProgress,type NativeFloorProgress,type FloorProgressImage} from "./NativeTomoAIProgress";
import {NativeTomoAIResult} from "./NativeTomoAIResult";
import type {Publication,WorkbenchSession} from "../app/dxfCaseResult";
import {previewCount} from "../bim/dxfCaseOverlay";
import {NativeTomoAIDxfCase,NativeTomoAIDxfCaseProgress,newDxfCaseDraft,type DxfCaseOptions,type DxfCaseDraft,type DxfCaseProgress} from "./NativeTomoAIDxfCase";

export type AgentMode = "quick" | "professional";
export type AgentScope = "project" | "selection";
export type {AgentAttachment} from "../app/nativeTomoAiAttachments";
export interface AgentSettings extends AgentBudget {
  mode:AgentMode; scope:AgentScope; builder:string; supervisor:string;
  grants:{text:boolean;images:boolean;publicResearch:boolean;supervisorReview:boolean;derivedText:boolean};
}
export interface SourceContinuationStatus {priorRunId?:string;eligible:boolean;reason?:string;consumedReportedTokens?:number;remainingTokens?:number;priorElapsedMs?:number;remainingTimeSeconds?:number;priorProviderAttempts?:number;priorRemoteCalls?:number|null;}
export interface RetainedFloorReviewInspection {eligible:boolean;priorRunId?:string;reason?:string;sourceSha256?:string;checkpointSha256?:string;previewSha256?:string;revision?:number;occurrences?:number;priorReportedTokens?:number;remainingTokens?:number;remainingSeconds?:number;builderProvider?:string;builderModel?:string;supervisorProvider?:string;supervisorModel?:string;}
export interface RetainedFloorReviewResult {state:string;priorSupervisorProvider:string;priorSupervisorModel:string;selectedSupervisorProvider:string;selectedSupervisorModel:string;selectedSupervisorChanged:boolean;decision?:string|null;deviations?:readonly string[];localCorrections?:readonly string[];userQuestion?:string|null;priorReportedTokens:number;newReportedTokens?:number|null;cumulativeReportedTokens:number;tokenUsageComplete:boolean;newProviderBoundaryAttempts:number;buildingComplete:false;projectWriteAuthorized:false;}
export interface AgentRunStatus {
  appendReview?:NativeAppendReview; sourceContinuation?:SourceContinuationStatus|null;newSegmentReportedTokens?:number|null;
  id:string; state:"running"|"preview"|"completed"|"cancelled"|"failed"|"conflict";
  message:string; progress?:string; referenceProgress?:NativeDwgReferenceProgress|null; reportedTokens?:number; elapsedSeconds?:number; geometryKind?:string; threeDimensionalModel?:boolean|null; appendEligible?:boolean; drawingReview?:{admittedSourceRows?:number;modelScaleAssumptionRequired?:boolean;page?:number;lineCount?:number;otherPathCount?:number;rasterOrImageCount?:number;recognizedRows?:number;unsupportedRows?:number;importedLineCount?:number;importedCurveCount?:number;unselectedOrUnsupportedCount?:number;unselectedNativeCurveCount?:number;omittedSourceRecords?:number;omittedSessionSegments?:number;sourceInsunits?:number;resolvedUnits?:string;scaleVerified?:boolean};
  dxfCaseProgress?:DxfCaseProgress; progressiveProgress?:NativeFloorProgress|null; designConfirmationNotices?:readonly DesignConfirmationNotice[]|null;
  providerBoundaryAttempts?:number|null;actualRemoteModelCalls?:number|null;tokenUsageComplete?:boolean;roleStages?:readonly {round:number;role:"builder"|"supervisor";provider_boundary_attempts:number|null;actual_remote_model_calls:number|null}[]|null;
  sourceConflict?:boolean; nativeRevision?:number|null; applyAvailable?:boolean; applyMessage?:string; nativeStatus?:string; planningOutcome?:string; supervisorDecision?:string; supervisorAccepted?:boolean; previewAvailable?:boolean; previewImage?:string; viewportPreview?:NativeBatchGhostV2; viewportMessage?:string;
}
export interface NativeTomoAIHost {
  readDwgReferenceProgress?(attachmentId:string):Promise<NativeDwgReferenceProgress|null>;
  readDwgOverlay?(attachment:AgentAttachment):Promise<NativeDwgOverlay>;
  copyDwgLayer?(attachment:AgentAttachment,layer:string):Promise<DwgEditableCopy>;
  compareDwgReferenceSheets?(setId:string,firstSheetId:string,secondSheetId:string):Promise<DwgReferenceComparison>;
  projectDwgReferenceRoi?(setId:string,parentSheetId:string,regionXY:[number,number,number,number]):Promise<DwgReferenceRoi>;
  inspectDwgReference?(attachmentId:string,units?:string):Promise<DwgReferenceSet>;
  readDwgReferenceImage?(setId:string,sheetId:string):Promise<DwgReferenceImage>;
  modelCatalog?():Promise<GoCatalog>;
  inspectRetainedFloor?(priorRunId?:string):Promise<RetainedFloorReviewInspection>;
  reviewRetainedFloor?(priorRunId:string,selectedReviewer:string):Promise<RetainedFloorReviewResult>;
  inspectContinuation?(priorRunId?:string):Promise<SourceContinuationStatus>;
  continueSource?(priorRunId:string):Promise<AgentRunStatus>;
  start(request:{prompt:string; settings:AgentSettings; attachments:readonly AgentAttachment[]}):Promise<AgentRunStatus>;
  startDxfCase?(request:{prompt:string;settings:AgentSettings;attachments:readonly AgentAttachment[];case:DxfCaseOptions}):Promise<AgentRunStatus>;
  poll(id:string):Promise<AgentRunStatus>;
  cancel(id:string):Promise<AgentRunStatus>;
  pickAttachments?():Promise<AgentAttachment[]>;
  dropAttachments?(files:File[]):Promise<AgentAttachment[]>;
  preview?(id:string,roots?:ReviewRoots):Promise<AgentRunStatus>;
  acknowledgeReview?(id:string,reviewId:string):Promise<boolean>;
  progressPreview?(id:string,sha256:string):Promise<FloorProgressImage>;
  stageViewport?(id:string,sequence:number,sha256:string,signal:AbortSignal):Promise<StageGhost|undefined>;
  apply?(id:string):Promise<AgentRunStatus>;
  discard?(id:string):Promise<AgentRunStatus>;
  sourceMatches?(id:string):boolean;
  locateConflict?(id:string,marker:ConflictMarker):boolean;
  models?:readonly string[]; defaultBuilder?:string; defaultSupervisor?:string;
  professionalAvailable?:boolean; dwgArchitectureAvailable?:boolean; dwgProfessionalAvailable?:boolean; budgetPolicy?:NativeTomoAIBudgetPolicy;
  selectionAvailable?:boolean; selectedLooseBody?:boolean;
  forgetAttachment?(id:string):Promise<void>;
}
const defaults:AgentSettings={mode:"quick",scope:"project",builder:"",supervisor:"",totalTokens:2000000,grants:{text:false,images:false,publicResearch:false,supervisorReview:false,derivedText:false}};
type Message={role:"user"|"assistant"; text:string};
function createConversation(){
  return {publication:undefined as Publication|undefined,catalog:undefined as GoCatalog|undefined,prompt:"",settings:{...defaults},attachments:[] as AgentAttachment[],dxfCase:newDxfCaseDraft(),referenceOverlay:undefined as NativeDwgOverlayView|undefined,referenceLoading:"",referenceError:"",messages:[] as Message[],status:undefined as AgentRunStatus|undefined,statusEpoch:0,busy:false,error:"",viewportRendered:false,viewportHidden:false,reviewPicking:false,viewedStage:undefined as StageGhost|undefined,stageMessage:"",progressImage:undefined as FloorProgressImage|undefined,continuation:undefined as SourceContinuationStatus|undefined,floorReview:undefined as RetainedFloorReviewInspection|undefined,floorReviewResult:undefined as RetainedFloorReviewResult|undefined,floorReviewModel:"",listeners:new Set<()=>void>()};
}
type Conversation=ReturnType<typeof createConversation>;
const sessions=new WeakMap<object,Conversation>();
function sessionState(project:object){
  let state=sessions.get(project);
  if(!state){state=createConversation();sessions.set(project,state);}
  return state;
}
function localHostMessage(error:unknown){
  const raw=typeof error==="string"?error:error instanceof Error?error.message:"";
  const safe=raw.replace(/[\u0000-\u001f\u007f]/g," ").replace(/(?:[A-Za-z]:\\|\/)(?:[^\s\x22\x27]+[\\/])+[^\s\x22\x27]+/g,"[local path]").replace(/https?:\/\/[^\s\x22\x27]+/gi,"[endpoint]").replace(/(?:Bearer\s+|sk-|api[_-]?key[=:]\s*)[^\s\x22\x27]+/gi,"[credential]").trim().slice(0,300);
  return safe||"Host action failed. Check the actual run before trying again.";
}
function notify(state:Conversation){state.listeners.forEach(listener=>listener());}
export function useNativeTomoAI(project:object,host:NativeTomoAIHost|undefined,selectedCount:number,hostMessage?:string,session?:WorkbenchSession){
  const state=useMemo(()=>sessionState(project),[project]);
  const [,rerender]=useState(0);
  const hostRef=useRef(host);hostRef.current=host;const available=!!host;
  useEffect(()=>{const listener=()=>rerender(x=>x+1);state.listeners.add(listener);listener();return()=>{state.listeners.delete(listener);};},[state]);
  useEffect(()=>{
    if(!available||!["running","preview"].includes(state.status?.state??""))return;
    let stopped=false;
    let polling=false;
    const timer=setInterval(()=>{
      const currentHost=hostRef.current;
      if(!currentHost||polling||state.busy||!state.status||!["running","preview"].includes(state.status.state))return;
      const id=state.status.id;
      const epoch=state.statusEpoch;
      polling=true;
      void currentHost.poll(id).then(status=>{if(!stopped&&!state.busy&&state.statusEpoch===epoch&&state.status?.id===id){if(status.state==="cancelled")state.dxfCase={...state.dxfCase,dismissed:true};const prior=state.status;state.status={...status,...(prior.appendReview?{appendReview:prior.appendReview}:{}),...(prior.previewImage?{previewImage:prior.previewImage}:{}),...(prior.viewportMessage?{viewportMessage:prior.viewportMessage}:{}),...(status.state==="preview"&&!status.sourceConflict&&prior.viewportPreview?{viewportPreview:prior.viewportPreview}:{})};state.referenceOverlay=applyDrawingReferenceProgress(state.referenceOverlay,status.referenceProgress);state.error="";if(prior.state==="running"&&status.state!=="running")state.messages.push({role:"assistant",text:status.message});}},()=>{if(!stopped&&!state.busy&&state.statusEpoch===epoch)state.error="Unable to read run status. No request was repeated.";}).finally(()=>{polling=false;notify(state);});
    },1000);
    return()=>{stopped=true;clearInterval(timer);};
  },[available,state,state.status?.state]);
  const edit=(patch:Partial<AgentSettings>)=>{if(patch.builder!==undefined&&patch.builder!==state.settings.builder)state.dxfCase={...state.dxfCase,allowText:false,allowDerivedText:false,allowLocalFallback:false};if((patch.builder!==undefined&&patch.builder!==state.settings.builder)||(patch.supervisor!==undefined&&patch.supervisor!==state.settings.supervisor))patch={...patch,grants:{text:false,images:false,publicResearch:false,supervisorReview:false,derivedText:false}};if(patch.mode!==undefined&&patch.mode!==state.settings.mode)patch={...patch,grants:{...state.settings.grants,supervisorReview:false}};state.settings={...state.settings,...patch};notify(state);};
  async function showDrawingReference(attachment:AgentAttachment){
    if(!host?.readDwgOverlay||attachment.kind!=="dwg"&&attachment.kind!=="dxf")return;
    if(state.referenceOverlay?.source.attachment_id===attachment.id){state.referenceOverlay={...state.referenceOverlay,shown:true};notify(state);return;}
    state.referenceLoading=attachment.id;state.referenceError="";notify(state);
    try{const source=await host.readDwgOverlay(attachment);if(state.referenceLoading===attachment.id&&state.attachments.some(a=>a.id===attachment.id))state.referenceOverlay={source,shown:true};}
    catch(e){if(state.referenceLoading===attachment.id)state.referenceError=localHostMessage(e);}
    finally{if(state.referenceLoading===attachment.id){state.referenceLoading="";notify(state);}}
  }
  function highlightDrawingRegion(region:NativeDwgRegion){if(state.referenceOverlay?.source.source_sha256===region.sourceSha256){state.referenceOverlay={...state.referenceOverlay,shown:true,region,progress:undefined};notify(state);}}
  const append=(attachments:AgentAttachment[])=>{if(attachments.some(a=>a.kind==="dwg"&&!state.attachments.some(old=>old.id===a.id)))state.settings={...state.settings,grants:{...state.settings.grants,images:false,derivedText:false}};if(attachments.some(a=>!state.attachments.some(old=>old.id===a.id)))state.dxfCase=newDxfCaseDraft();state.attachments=[...new Map([...state.attachments,...attachments.map(initializeAttachment)].map(item=>[item.id,item])).values()];notify(state);const newest=[...attachments].reverse().find(a=>a.kind==="dwg"||a.kind==="dxf");if(newest&&!(host?.startDxfCase&&state.attachments.length===2&&state.attachments.every(a=>a.kind==="dxf")))void showDrawingReference(newest);};
  async function action(operation:()=>Promise<AgentRunStatus>,publishing=false){
    if(state.busy)return;
    state.statusEpoch++;
    state.busy=true;state.error="";notify(state);
    try{
      const prior=state.status,owner=session?.active(),lease=session?.current(),roots=prior?.appendReview?.roots;
      const status=await operation();
      if(publishing&&owner&&lease&&session?.active()===owner&&roots&&status.id===prior?.id&&status.state==="completed"&&status.nativeRevision===lease.revision+1){
        state.publication={owner,documentId:lease.documentId,revision:status.nativeRevision,phase:"applied",count:roots.rootObjectIds.length+roots.rootInstanceIds.length};
      }
      state.status=status.id===prior?.id&&status.state==="completed"&&prior.progressiveProgress?.completed===true&&!status.progressiveProgress?{...status,progressiveProgress:prior.progressiveProgress}:status;state.progressImage=undefined;if(prior?.id!==status.id||status.state==="cancelled"||status.nativeRevision!==undefined)state.viewedStage=undefined;state.viewportRendered=false;state.viewportHidden=false;if(!status.appendReview)state.reviewPicking=false;if(status.state!=="running")state.messages.push({role:"assistant",text:status.message});}
    catch(error){state.error=localHostMessage(error);}
    finally{state.statusEpoch++;state.busy=false;notify(state);}
  }
  const progress=state.status?.progressiveProgress,stagedId=state.status?.id,phase=state.status?.state;
  const phaseViewable=state.status?.nativeStatus!=="cancellation_requested"&&(phase==="running"||phase==="preview"||(phase==="completed"&&state.status?.nativeRevision==null));
  const liveConflict=!!state.status&&(!!state.status.sourceConflict||(phaseViewable&&host?.sourceMatches?.(state.status.id)===false));
  const sequence=progress?.sequence,previewSha=progress?.preview_sha256;
  const stageOff=state.viewportHidden||!phaseViewable||liveConflict||!!state.status?.viewportPreview;
  useEffect(()=>{
    if(!stagedId||sequence===undefined||typeof previewSha!=="string"||stageOff||!hostRef.current?.stageViewport||
      (state.viewedStage?.nativeStage.runId===stagedId&&state.viewedStage.nativeStage.sequence===sequence))return;
    const controller=new AbortController();
    // Stage projection never owns the action-busy slot. Camera, selection,
    // layer inspection, and cancellation remain independent.
    void hostRef.current.stageViewport(stagedId,sequence,previewSha,controller.signal).then(stage=>{
      if(controller.signal.aborted||state.status?.id!==stagedId)return;
      if(stage){state.viewedStage=stage;state.viewportRendered=false;state.stageMessage="";}
      else state.stageMessage="Native stage geometry unavailable; the raster preview remains separate.";
      notify(state);
    },()=>{
      if(!controller.signal.aborted&&state.status?.id===stagedId){
        state.stageMessage="Native stage geometry unavailable; the raster preview remains separate.";notify(state);
      }
    });
    return()=>controller.abort();
  },[state,stagedId,sequence,previewSha,stageOff]);
  const staged=state.status?.viewportPreview??(state.viewedStage?.nativeStage.runId===stagedId?state.viewedStage:undefined);
  const viewportGhost=useMemo(()=>staged&&stagedId&&!liveConflict&&!state.viewportHidden&&phaseViewable?{...staged,rendered:()=>{
      if(state.status?.id===stagedId&&(state.status.viewportPreview===staged||state.viewedStage===staged)&&!state.viewportHidden&&
        hostRef.current?.sourceMatches?.(stagedId)!==false&&!state.viewportRendered){
          state.viewportRendered=true;notify(state);
          const review=state.status.appendReview;
          if(review&&hostRef.current?.acknowledgeReview)void hostRef.current.acknowledgeReview(stagedId,review.id).then(ok=>{
            if(state.status?.appendReview?.id===review.id&&state.viewportRendered&&!state.viewportHidden&&hostRef.current?.sourceMatches?.(stagedId)!==false){
              state.status={...state.status,applyAvailable:ok};notify(state);
            }
          },()=>{if(state.status?.appendReview?.id===review.id){state.error="Unable to acknowledge the rendered native review. Preview again.";notify(state);}});
        }
    }}:undefined,[staged,stagedId,liveConflict,state,state.viewportHidden,phaseViewable]);
  const changeReview=(roots:ReviewRoots)=>{
    const status=state.status,currentHost=hostRef.current;
    if(!status?.appendReview||!currentHost?.preview||state.busy||liveConflict)return;
    state.viewportRendered=false;
    state.status={...status,viewportPreview:undefined,applyAvailable:false,previewImage:undefined,
      appendReview:{...status.appendReview,roots}};
    return action(()=>currentHost.preview!(status.id,roots));
  };
  const activeReview=state.status?.appendReview;
  useEffect(()=>{
    if(!activeReview||!viewportGhost||!state.viewportRendered||!state.reviewPicking||state.busy||liveConflict)return;
    return openNativeReviewPicking(viewportGhost,activeReview,(rows:readonly ReviewRoot[])=>{
      changeReview(reviewRoots(activeReview.rows,r=>selectedReviewRoot(activeReview.roots,r)&&!rows.some(row=>row.id===r.id&&row.kind===r.kind)));
    });
  },[activeReview,viewportGhost,state.viewportRendered,state.reviewPicking,state.busy,liveConflict]);
  const catalogSupervisor=state.catalog?.models.some(m=>m.selectable&&m.pngJpegVision)===true;
  const professionalAvailable=host?.professionalAvailable===true||catalogSupervisor;
  const paired=!!host?.startDxfCase&&state.attachments.length===2&&state.attachments.every(a=>a.kind==="dxf");
  const builderModel=goRoleModel(state.catalog,(paired?"":state.settings.builder)||host?.defaultBuilder);
  const supervisorModel=paired?undefined:goRoleModel(state.catalog,state.settings.supervisor||host?.defaultSupervisor);
  const mode=paired?"quick":state.settings.mode, scope=paired?"project":state.settings.scope;
  const roleIssue=!paired&&(!!(builderModel&&(!builderModel.selectable||state.settings.grants.images&&!builderModel.pngJpegVision))||mode==="professional"&&(!state.settings.supervisor&&!host?.defaultSupervisor||!!supervisorModel&&(!supervisorModel.selectable||!supervisorModel.pngJpegVision)));
  const drawingIssue=paired?undefined:drawingProblem(state.attachments,state.settings.grants,mode,host?.dwgArchitectureAvailable===true,host?.dwgProfessionalAvailable===true||catalogSupervisor);
  const selectionIssue=scope==="selection"&&(!host?.selectionAvailable||!host.selectedLooseBody||mode!=="quick"||state.attachments.length>0||state.settings.grants.images||state.settings.grants.derivedText||state.settings.grants.publicResearch||state.settings.grants.supervisorReview);
  const {architectureId,structureId,sharedUnits,allowLocalFallback,allowText,allowDerivedText}=state.dxfCase;
  const rolesAssigned=architectureId!==structureId&&[architectureId,structureId].every(id=>state.attachments.some(a=>a.id===id));
  const sendBlocked=!host||!!drawingIssue||selectionIssue||roleIssue||!state.prompt.trim()||state.busy||["running","preview"].includes(state.status?.state??"")||
    (paired?!rolesAssigned||!allowText||!allowDerivedText:!state.settings.grants.text||mode==="professional"&&!state.settings.grants.supervisorReview||scope==="selection"&&!selectedCount);
  return {state,host,session,updatePublication:(prior:Publication,next:Publication)=>{if(state.publication===prior){state.publication=next;notify(state);}},selectedCount,changeReview,setReviewPicking:(next:boolean)=>{state.reviewPicking=next;notify(state);},hostMessage,edit,liveConflict,viewportGhost,referenceOverlay:paired?undefined:state.referenceOverlay,showDrawingReference,highlightDrawingRegion,selectDrawingLayer:(selectedLayer?:string)=>{if(state.referenceOverlay){state.referenceOverlay={...state.referenceOverlay,selectedLayer};notify(state);}},displayDwgProgress:(actual:NativeDwgReferenceProgress|null)=>{const next=applyDrawingReferenceProgress(state.referenceOverlay,actual);if(next!==state.referenceOverlay){state.referenceOverlay=next;notify(state);}},hideDrawingReference:()=>{if(state.referenceOverlay){state.referenceOverlay={...state.referenceOverlay,shown:false};notify(state);}},drawingIssue,selectionIssue,roleIssue,professionalAvailable,builderModel,supervisorModel,paired,mode,scope,sendBlocked,
    editDxfCase:(patch:Partial<DxfCaseDraft>)=>{state.dxfCase={...state.dxfCase,dismissed:false,...patch};notify(state);},
    refreshCatalog:async()=>{if(!host?.modelCatalog||state.busy)return;state.busy=true;state.error="";notify(state);try{state.catalog=await host.modelCatalog();}catch(error){state.error=localHostMessage(error);}finally{state.busy=false;notify(state);}},
    inspectRetainedFloor:async()=>{if(!host?.inspectRetainedFloor||state.busy)return;state.busy=true;state.error="";notify(state);try{state.floorReviewModel="";state.floorReview=await host.inspectRetainedFloor(state.status?.state==="failed"?state.status.id:undefined);}catch(error){state.error=localHostMessage(error);}finally{state.busy=false;notify(state);}},
    chooseFloorReviewer:(choice:string)=>{state.floorReviewModel=choice;notify(state);},
    reviewRetainedFloor:async()=>{const id=state.floorReview?.priorRunId,choice=state.floorReviewModel;if(!id||!state.floorReview?.eligible||!host?.reviewRetainedFloor||!retainedReviewerOptions(host.defaultSupervisor,state.catalog).some(m=>m.value===choice)||state.busy||["running","preview"].includes(state.status?.state??""))return;state.busy=true;state.floorReview=undefined;state.floorReviewResult=undefined;state.error="";notify(state);try{state.floorReviewResult=await host.reviewRetainedFloor(id,choice);}catch(e){state.error=localHostMessage(e);}finally{state.busy=false;notify(state);}},
    inspectContinuation:async()=>{if(!host?.inspectContinuation||state.busy)return;state.busy=true;state.error="";notify(state);try{state.continuation=await host.inspectContinuation(state.status?.state==="failed"?state.status.id:undefined);}catch(error){state.error=localHostMessage(error);}finally{state.busy=false;notify(state);}},
    continueSource:()=>{const id=state.continuation?.priorRunId;if(!host?.continueSource||!state.continuation?.eligible||!id||state.busy||["running","preview"].includes(state.status?.state??""))return;state.continuation=undefined;return action(()=>host.continueSource!(id));},
    editAttachment:(id:string,patch:AttachmentOptions)=>{state.attachments=state.attachments.map(a=>a.id===id?{...a,...patch}:a);notify(state);},
    inspectProgress:async()=>{const id=state.status?.id,sha=state.status?.progressiveProgress?.preview_sha256;if(!id||!sha||!host?.progressPreview||state.busy)return;state.busy=true;state.error="";notify(state);try{const image=await host.progressPreview(id,sha);if(state.status?.id===id&&state.status.progressiveProgress?.preview_sha256===image.sha256)state.progressImage=image;}catch(error){state.error=localHostMessage(error);}finally{state.busy=false;notify(state);}},
    hideViewport:()=>{state.viewportHidden=true;state.viewportRendered=false;notify(state);},
    showViewport:()=>{state.viewportHidden=false;state.viewportRendered=false;notify(state);},
    setPrompt:(prompt:string)=>{state.prompt=prompt;notify(state);},
    removeAttachment:async(id:string)=>{try{await host?.forgetAttachment?.(id);if(state.attachments.some(a=>a.id===id&&a.kind==="dwg"))state.settings={...state.settings,grants:{...state.settings.grants,images:false,derivedText:false}};state.attachments=state.attachments.filter(a=>a.id!==id);state.dxfCase=newDxfCaseDraft();if(state.referenceOverlay?.source.attachment_id===id)state.referenceOverlay=undefined;if(state.referenceLoading===id){state.referenceLoading="";state.referenceError="";}notify(state);}catch{state.error="Attachment removal failed.";notify(state);}},
    pick:async()=>{try{if(host?.pickAttachments)append(await host.pickAttachments());}catch(error){state.error=localHostMessage(error);notify(state);}},
    drop:async(files:File[])=>{try{if(host?.dropAttachments)append(await host.dropAttachments(files));}catch(error){state.error=localHostMessage(error);notify(state);}},
    send:()=>{if(!host||sendBlocked)return;
      state.publication=undefined;
      const prompt=state.prompt, attachments=[...state.attachments];
      const settings={...state.settings,...(builderModel&&state.settings.maxOutputTokens==null?{maxOutputTokens:host.budgetPolicy?.maxOutputTokens}:{})};
      state.messages.push({role:"user",text:prompt});state.prompt="";state.continuation=undefined;state.floorReview=undefined;state.floorReviewResult=undefined;state.floorReviewModel="";
      if(paired)state.dxfCase={...state.dxfCase,dismissed:false,allowText:false,allowDerivedText:false,allowLocalFallback:false};
      notify(state);
      return action(()=>paired?host.startDxfCase!({prompt,attachments:attachments.map(initializeAttachment),settings:{
        ...settings,mode:"quick",scope:"project",builder:"",supervisor:"",grants:{text:allowText,derivedText:allowDerivedText,images:false,publicResearch:false,supervisorReview:false}
      },case:{architectureId,structureId,...(sharedUnits?{sharedUnits}:{}),allowLocalFallback}}):host.start({prompt,settings,attachments}));},
    runAction:(kind:"cancel"|"preview"|"apply"|"discard")=>{const id=state.status?.id;const fn=host?.[kind];if(kind==="apply"&&(!state.status?.applyAvailable||liveConflict||((state.status.appendReview||scope==="selection")&&!state.viewportRendered)))return;if(id&&fn){if(paired&&(kind==="cancel"||kind==="discard")){state.dxfCase={...state.dxfCase,dismissed:true};state.viewportHidden=true;state.referenceOverlay=undefined;}return action(()=>fn.call(host,id),kind==="apply"&&paired);}}
  };
}
export type NativeTomoAIConversation=ReturnType<typeof useNativeTomoAI>;
export function NativeTomoAIPanel({conversation:c,language,floorPort,inspect}:{inspect?:()=>void;conversation:NativeTomoAIConversation;language:AppLanguage;floorPort?:FloorUnderlayPort}){
  const fileInput=useRef<HTMLInputElement>(null);
  const dropFiles=useRef(c.drop);dropFiles.current=c.drop;
  const [uploading,setUploading]=useState(0);
  const zh=language==="zh-CN", t=(en:string,cn:string)=>zh?cn:en;
  const {state:s,host}=c;
  const [locateMessage,setLocateMessage]=useState("");
  useEffect(()=>setLocateMessage(""),[s.status?.id,s.status?.sourceConflict]);
  const soleDwg=s.attachments.length===1&&s.attachments[0].kind==="dwg"&&host?.dwgArchitectureAvailable===true;
  const dwgConcept=soleDwg&&s.settings.grants.images;
  const running=s.status?.state==="running", preview=s.status?.state==="preview", blocked=s.busy||running||preview||uploading>0;
  const blockedRef=useRef(blocked);blockedRef.current=blocked;
  const runDrop=async(files:File[])=>{if(blockedRef.current||!files.length)return;setUploading(n=>n+1);try{await dropFiles.current(files);}finally{setUploading(n=>Math.max(0,n-1));}};
  useEffect(()=>{
    const input=fileInput.current;if(!input)return;
    const chosen=()=>{const files=Array.from(input.files??[]);if(files.length&&!blockedRef.current){setUploading(n=>n+1);void dropFiles.current(files).finally(()=>{setUploading(n=>Math.max(0,n-1));input.value="";});}else{input.value="";}};
    input.addEventListener("change",chosen);return()=>input.removeEventListener("change",chosen);
  },[]);
  const sourceContinuationRelevant=!s.status||s.status.planningOutcome==="schedule_not_ready";
  const retainedReviewRelevant=!s.status||s.status.planningOutcome==="floor_review_incomplete"||!!s.status.progressiveProgress?.preview_sha256&&s.status.progressiveProgress.completed!==true;
  return <section className="native-tomoai" aria-label="TOMOAI" onKeyDown={e=>e.stopPropagation()}
    onDragOver={e=>{if(host?.dropAttachments&&!blocked)e.preventDefault();}}
    onDrop={e=>{if(host?.dropAttachments&&!blocked){e.preventDefault();e.stopPropagation();void runDrop(Array.from(e.dataTransfer.files));}}}>
    <div className="native-tomoai__modes" role="group" aria-label={t("Modeling mode","建模模式")}>
      <button type="button" aria-pressed={c.mode==="quick"} disabled={blocked||c.paired} onClick={()=>c.edit({mode:"quick"})}>{t("Quick","快速")}</button>
      <button type="button" aria-pressed={c.mode==="professional"} disabled={blocked||c.paired||!c.professionalAvailable} onClick={()=>c.edit({mode:"professional"})}>{t("Professional","专业")}</button>
    </div>
    {!host&&<p role="status">{c.hostMessage||t("Native TOMOAI service is not connected. No model request will be sent.","尚未连接原生 TOMOAI 服务，不会发送模型请求。")}</p>}
    <label>{t("Context","上下文")} <select disabled={blocked||c.paired} value={c.scope} onChange={e=>c.edit({scope:e.target.value as AgentScope})}>
      <option value="project">{t("Whole project","整个项目")}</option><option value="selection" disabled={!host?.selectionAvailable}>{t("Selection","当前选择")} ({c.selectedCount})</option>
    </select></label><small>{t("Current native selection","当前原生选择")}: {c.selectedCount}</small>
    <NativeDwgSourceWarning view={s.referenceOverlay} language={language}/>
    {floorPort&&<NativeFloorUnderlayList port={floorPort} language={language} onShow={c.hideDrawingReference}/>}
    <details><summary>{t("Advanced settings","高级设置")}</summary>
      {c.paired?<small>{t("Paired DXF cases use the installed Builder.","DXF 联合建模使用已配置的建模模型。")}</small>:<NativeTomoAIModelChoices builder={s.settings.builder} supervisor={s.settings.supervisor} defaultBuilder={host?.defaultBuilder} defaultSupervisor={host?.defaultSupervisor} catalog={s.catalog} visionRequired={s.settings.grants.images} professional={c.mode==="professional"} blocked={blocked} language={language} edit={(role,model)=>c.edit({[role]:model})} refresh={host?.modelCatalog?()=>void c.refreshCatalog():undefined}/>}
      <NativeTomoAIBudgetSettings settings={s.settings} policy={{...host?.budgetPolicy,...(c.builderModel?.outputTokens?{builderOutputLimit:c.builderModel.outputTokens,builderOutputLimitBasis:"advertised_catalog_not_live_probe",defaultOutputTokens:host?.budgetPolicy?.maxOutputTokens}:{}),...(c.supervisorModel?.outputTokens?{supervisorOutputLimit:c.supervisorModel.outputTokens}:{})}} professional={c.mode==="professional"} blocked={blocked} language={language} edit={c.edit}/>
    </details>
    <div className="native-tomoai__messages" aria-label={t("Conversation","对话")} aria-live="polite">{!s.messages.length&&<p className="native-tomoai__empty">{t("Describe a modeling task to start this project’s conversation.","描述建模任务，开始当前项目的对话。")}</p>}{s.messages.map((m,i)=><p key={i}><strong>{m.role==="user"?t("You","你"):"TOMOAI"}:</strong> {m.text}</p>)}</div>
    {c.liveConflict&&<p role="alert">{t("Project changed after this run started. Current-document apply is unavailable.","运行开始后项目已更改，暂不可应用到当前项目。")}</p>}
    {s.status&&<div role="status"><strong>{s.status.state}</strong> {s.status.message}
      {s.status.dxfCaseProgress&&<div><NativeTomoAIDxfCaseProgress progress={s.status.dxfCaseProgress} language={language}/><small>{t("Preview components","预览构件")} · {previewCount(c.viewportGhost)??"—"}</small></div>}
      <details><summary>{t("Run details","运行详情")}</summary><p>{s.status.progress??s.status.planningOutcome??s.status.nativeStatus}</p><p>{t("Reported tokens","实际报告 Token")}: {s.status.reportedTokens??t("Unknown","未知")} · {s.status.elapsedSeconds??"—"}s{s.status.tokenUsageComplete===false?t(" · Usage incomplete"," · 计量尚不完整"):""}</p>{s.status.providerBoundaryAttempts!=null&&<p>{t("Provider attempts","实际模型请求尝试")}: {s.status.providerBoundaryAttempts} · {t("Remote calls","远程调用")}: {s.status.actualRemoteModelCalls??t("Unknown","未知")}</p>}{s.status.roleStages?.map((r,i)=><p key={i}>{t("Round","轮次")} {r.round} · {r.role==="builder"?t("Builder","建模 Agent"):t("Supervisor","监督 Agent")} · {t("Requests","请求")}: {r.provider_boundary_attempts??t("Unknown","未知")}</p>)}</details>
    </div>}
    {!c.paired&&!blocked&&retainedReviewRelevant&&host?.inspectRetainedFloor&&<RetainedFloorReviewCard inspection={s.floorReview} selected={s.floorReviewModel} defaultSupervisor={host.defaultSupervisor} catalog={s.catalog} language={language} inspect={()=>void c.inspectRetainedFloor()} choose={c.chooseFloorReviewer} refresh={host.modelCatalog?()=>void c.refreshCatalog():undefined} review={host.reviewRetainedFloor?()=>void c.reviewRetainedFloor():undefined}/>}
    {s.floorReviewResult&&<div><strong>{t("Retained floor review result","此层监督结果")}: {s.floorReviewResult.decision??s.floorReviewResult.state}</strong><small>{t("New reported tokens","本次已报告 Token")}: {s.floorReviewResult.newReportedTokens?.toLocaleString("en-US")??t("Unknown","未知")} · {t("Total reported tokens","累计已报告 Token")}: {s.floorReviewResult.cumulativeReportedTokens.toLocaleString("en-US")}{!s.floorReviewResult.tokenUsageComplete&&t(" · Usage incomplete"," · 计量不完整")}</small><small>{t("Prior supervisor","原监督")}: {s.floorReviewResult.priorSupervisorProvider}:{s.floorReviewResult.priorSupervisorModel} · {t("Selected reviewer","本次监督")}: {s.floorReviewResult.selectedSupervisorProvider}:{s.floorReviewResult.selectedSupervisorModel}</small>{s.floorReviewResult.deviations?.map((v,i)=><p key={i}>{v}</p>)}{s.floorReviewResult.localCorrections?.map((v,i)=><p key={i}>{v}</p>)}{s.floorReviewResult.userQuestion&&<p>{s.floorReviewResult.userQuestion}</p>}<small>{t("Review only; the building is not complete and no geometry was applied.","仅监督；整栋尚未完成，没有应用任何几何。")}</small></div>}
    {!c.paired&&!blocked&&sourceContinuationRelevant&&host?.inspectContinuation&&<div><button type="button" onClick={()=>void c.inspectContinuation()}>{t("Check previous source task","检查上次识图任务")}</button>{s.continuation&&<div>{s.continuation.eligible?<><small>{t("Previously reported tokens","已报告 Token")}: {s.continuation.consumedReportedTokens?.toLocaleString("en-US")} · {t("Remaining allowance","剩余额度")}: {s.continuation.remainingTokens?.toLocaleString("en-US")} · {t("Remaining time","剩余时间")}: {s.continuation.remainingTimeSeconds}s</small><button type="button" disabled={!host.continueSource} onClick={()=>void c.continueSource()}>{t("Continue same task","继续同一任务")}</button><small>{t("Keeps the original prompt, drawing, model roles and derived image/text review permissions; no previous request is replayed.","沿用原任务指令、图纸、模型角色与派生图文复核权限，不重放已完成请求。")}</small></>:<p>{s.continuation.reason}</p>}</div>}</div>}
    {s.status?.sourceContinuation&&<small>{t("Continuing prior source task","正在续接原识图任务")} · {t("Prior reported tokens","前段已报告 Token")}: {s.status.sourceContinuation.consumedReportedTokens?.toLocaleString("en-US")} · {t("New segment reported tokens","续段已报告 Token")}: {s.status.newSegmentReportedTokens?.toLocaleString("en-US")??t("Unknown","未知")}</small>}
    {s.status?.progressiveProgress&&<NativeTomoAIProgress progress={s.status.progressiveProgress} planningOutcome={s.status.planningOutcome} image={s.progressImage} canInspect={!!host?.progressPreview} blocked={s.busy} language={language} inspect={()=>void c.inspectProgress()}/>}
    {s.status?.geometryKind&&<p>{t("Native result","原生结果")}: {s.status.geometryKind==="pdf_reference_lines"?t("PDF reference curves (2D)","PDF 参考线（二维）"):s.status.geometryKind==="dwg_architectural_concept"?(s.status.threeDimensionalModel===true?t("DWG editable architectural concept (not surveyed)","DWG 可编辑建筑概念模型（非实测）"):t("DWG architectural concept request (not verified)","DWG 建筑概念请求（尚未验证）")):s.status.geometryKind==="dwg_reference_curves"?t("DWG selected reference curves","DWG 所选参考曲线"):s.status.geometryKind==="dwg_reference_and_native_solid"?t("DWG selected references and native solid","DWG 所选参考及原生实体"):s.status.geometryKind==="dxf_reference_curves"?t("DXF selected reference curves","DXF 所选参考曲线"):s.status.geometryKind==="dxf_reference_and_native_solid"?t("DXF selected references and native solid","DXF 所选参考及原生实体"):s.status.geometryKind}{s.status.threeDimensionalModel===false?t(" · Not a 3D building"," · 非三维建筑模型"):""}</p>}
    {s.status?.drawingReview&&<small>{s.status.drawingReview.admittedSourceRows!=null?t("Admitted exact source rows","纳入精确源记录")+": "+s.status.drawingReview.admittedSourceRows+" · ":""}{s.status.drawingReview.modelScaleAssumptionRequired===true?t("Model scale is an assumption","模型尺度为假设")+" · ":""}{s.status.drawingReview.page!=null?t("Page","页")+" "+s.status.drawingReview.page+" · ":""}{s.status.drawingReview.lineCount!=null?t("Lines","线段")+": "+s.status.drawingReview.lineCount+" · ":""}{s.status.drawingReview.otherPathCount!=null?t("Other paths","其他路径")+": "+s.status.drawingReview.otherPathCount+" · ":""}{s.status.drawingReview.rasterOrImageCount!=null?t("Raster/images","栅格/图片")+": "+s.status.drawingReview.rasterOrImageCount+" · ":""}{s.status.drawingReview.recognizedRows!=null?t("Recognized rows","已识别记录")+": "+s.status.drawingReview.recognizedRows+" · ":""}{s.status.drawingReview.unsupportedRows!=null?t("Unsupported rows","未支持记录")+": "+s.status.drawingReview.unsupportedRows+" · ":""}{s.status.drawingReview.importedLineCount!=null?t("Imported reference lines","已导入参考线")+": "+s.status.drawingReview.importedLineCount+" · ":""}{s.status.drawingReview.importedCurveCount!=null?t("Imported reference curves","已导入参考曲线")+": "+s.status.drawingReview.importedCurveCount+" · ":""}{s.status.drawingReview.unselectedOrUnsupportedCount!=null?t("Unselected or unsupported","未选或不支持")+": "+s.status.drawingReview.unselectedOrUnsupportedCount+" · ":""}{s.status.drawingReview.unselectedNativeCurveCount!=null?t("Unselected native curves","未选择的原生曲线")+": "+s.status.drawingReview.unselectedNativeCurveCount+" · ":""}{s.status.drawingReview.omittedSourceRecords!=null?t("Omitted source records","遗漏源记录")+": "+s.status.drawingReview.omittedSourceRecords+" · ":""}{s.status.drawingReview.omittedSessionSegments!=null?t("Omitted native segments","遗漏原生线段")+": "+s.status.drawingReview.omittedSessionSegments+" · ":""}{s.status.drawingReview.sourceInsunits!=null?`$INSUNITS ${s.status.drawingReview.sourceInsunits} · `:""}{s.status.drawingReview.resolvedUnits?t("Resolved units","实际使用单位")+": "+s.status.drawingReview.resolvedUnits+" · ":""}{s.status.drawingReview.scaleVerified===false?t("Scale not verified","比例尺未验证"):""}</small>}
    <NativeTomoAIDesignNotices notices={s.status?.designConfirmationNotices} language={language} onLocate={!c.liveConflict&&s.status?.id&&host?.locateConflict?marker=>{
      const located=host.locateConflict!(s.status!.id,marker);setLocateMessage(located?"":t("Current evidence or viewport unavailable. Reopen the current review.","当前证据或视口不可用，请重新打开当前审核。"));
    }:undefined}/>{locateMessage&&<small role="status">{locateMessage}</small>}
    {s.status?.supervisorDecision&&<p>{t("Supervisor","监督 Agent")}: {s.status.supervisorDecision}{s.status.supervisorAccepted===true?t(" · Accepted"," · 已通过"):""}</p>}
    {s.error&&<p role="alert">{s.error}</p>}
    {c.viewportGhost&&<p role="status">{s.viewportRendered?t("Native viewport preview drawn","原生视口预览已绘制"):t("Preparing native viewport preview","正在准备原生视口预览")} <button type="button" onClick={c.hideViewport}>{t("Hide preview","隐藏预览")}</button></p>}
    {stageGhost(c.viewportGhost)&&<small role="status" aria-label={t("Isolated review legend","隔离审核图例")}>
      {(["added","modified","pending"] as const).map((kind,i)=><span key={kind} style={{marginInlineEnd:8}}>
        <span aria-hidden="true" style={{color:`rgb(${stageTint[kind].join(",")})`}}>● </span>
        {[t("Added","新增"),t("Modified (prior in grey)","修改（灰色为修改前）"),t("Pending review","待确认")][i]}
      </span>)}
    </small>}
    {s.viewportHidden&&(s.viewedStage||s.status?.viewportPreview)&&!c.liveConflict&&<button type="button" onClick={c.showViewport}>{t("Show native stage","显示原生阶段")}</button>}
    {s.stageMessage&&s.status?.state==="running"&&!s.viewportHidden&&<small>{t("Native stage geometry unavailable; the raster preview remains separate.","原生阶段几何暂不可用；栅格预览单独展示。")}</small>}
    {s.status?.viewportMessage&&<small>{s.status.viewportMessage}</small>}
    {s.status?.applyMessage&&<small>{s.status.applyMessage}</small>}
    {s.status?.previewImage&&<figure><img alt={t("Native isolated draft render","原生隔离草案渲染")} src={s.status.previewImage} style={{maxWidth:"100%"}}/><figcaption>{t("Native render of isolated draft. The viewport ghost, when available, is read-only.","原生隔离草案渲染。视口预览仅供查看。")}</figcaption></figure>}
    {inspect&&c.session&&(s.publication||c.paired&&preview)&&<NativeTomoAIResult key={s.status?.id} c={c} zh={zh} session={c.session} inspect={inspect}/>}
    {s.status?.appendReview&&preview&&<NativeTomoAIRootReview review={s.status.appendReview} language={language} disabled={s.busy||c.liveConflict} picking={s.reviewPicking} setPicking={c.setReviewPicking} change={roots=>void c.changeReview(roots)}/>}
    {(preview||s.status?.previewAvailable)&&<div className="native-tomoai__modes"><button disabled={!host?.preview||s.busy||!s.status?.previewAvailable} onClick={()=>void c.runAction("preview")}>{t("Preview","预览")}</button>
      <button disabled={!host?.apply||!s.status?.applyAvailable||s.busy||c.liveConflict||((c.scope==="selection"||!!s.status?.appendReview)&&!s.viewportRendered)} onClick={()=>void c.runAction("apply")}>{c.paired&&inspect?t("Confirm · one transaction","确认提交 · 单步"):t("Apply","应用")}</button><button disabled={!host?.discard||s.busy} onClick={()=>void c.runAction("discard")}>{t("Discard","舍弃")}</button></div>}
    <div className="native-tomoai__attachments"><button type="button" disabled={(!host?.pickAttachments&&!host?.dropAttachments)||blocked} onClick={()=>host?.pickAttachments?void c.pick():fileInput.current?.click()}>{t("Attach file","添加附件")}</button>
      <input ref={fileInput} type="file" multiple hidden accept=".pdf,.dwg,.dxf,.png,.jpg,.jpeg,.gif,.webp"/>
      <small>{t("PDF, DWG, DXF and images; model files currently use CAD import.","PDF、DWG、DXF、图片；模型文件暂用 CAD 导入。")}</small>
      {s.attachments.map(item=><div key={item.id}>{c.paired?<article className="native-tomoai__attachment"><div><strong>{item.name}</strong><button type="button" disabled={blocked} aria-label={t("Remove","移除")+" "+item.name} onClick={()=>void c.removeAttachment(item.id)}>×</button></div><small>{t("Declared units","声明单位")}: {item.sourceUnits??t("Not yet read","待读取")}</small></article>:<NativeTomoAIAttachmentCard attachment={item} language={language} disabled={blocked} edit={patch=>c.editAttachment(item.id,patch)} remove={()=>void c.removeAttachment(item.id)} dwgArchitecture={soleDwg&&(s.settings.mode==="quick"||host?.dwgProfessionalAvailable===true)?{enabled:!!dwgConcept,setEnabled:enabled=>{if(!enabled&&item.sourceUnits==="Unitless")c.editAttachment(item.id,{units:undefined});c.edit({grants:{...s.settings.grants,images:enabled,derivedText:enabled}});}}:undefined}/>}
      {!c.paired&&(item.kind==="dwg"||item.kind==="dxf")&&host?.readDwgOverlay&&<div className="native-tomoai__reference"><button type="button" disabled={s.referenceLoading===item.id} onClick={()=>s.referenceOverlay?.source.attachment_id===item.id&&s.referenceOverlay.shown?c.hideDrawingReference():void c.showDrawingReference(item)}>{s.referenceLoading===item.id?t("Reading native source linework…","正在读取原生图纸线条…"):s.referenceOverlay?.source.attachment_id===item.id&&s.referenceOverlay.shown?t("Hide drawing in viewport","隐藏视口参考图纸"):t("Show drawing in viewport","在视口显示参考图纸")}</button>{s.referenceOverlay?.source.attachment_id===item.id&&<small>{t("Read-only native XY drawing; virtual Block display, not project geometry.","只读原生 XY 图纸；虚拟展开图块，不是项目几何。")} {s.referenceOverlay.source.segment_count} {t("segments","显示线段")} · {s.referenceOverlay.source.source_layer_count} {t("source layers","源图层")} · {s.referenceOverlay.source.source_block_definition_count} {t("Block definitions","源图块定义")} · {s.referenceOverlay.source.unitless_display_only?t("Unitless: raw display coordinates, uncalibrated.","无单位：原始显示坐标，未校准。"):t("Declared-unit display; scale unverified.","按声明单位显示，比例未核实。")} {t("Text glyphs not rendered.","尚未显示文字字形。")}</small>}{s.referenceOverlay?.source.attachment_id===item.id&&<NativeDwgSourceTools key={item.id} view={s.referenceOverlay} attachment={item} language={language} selectLayer={c.selectDrawingLayer} copy={item.kind==="dwg"?host.copyDwgLayer:undefined}/>}{s.referenceOverlay?.source.attachment_id===item.id&&floorPort&&<NativeCadFloorOverlayBinding key={item.id+":"+(s.referenceOverlay.selectedLayer??"")} source={s.referenceOverlay.source} sourceName={item.name} layer={s.referenceOverlay.selectedLayer} port={floorPort} language={language}/>} {s.referenceError&&<small role="alert">{s.referenceError}</small>}</div>}{item.kind==="dwg"&&host?.inspectDwgReference&&host.readDwgReferenceImage&&<NativeDwgReferenceInspector floorPort={floorPort} onFloorBound={c.hideDrawingReference} attachment={item} disabled={blocked} language={language} inspect={host.inspectDwgReference} readImage={host.readDwgReferenceImage} projectRoi={host.projectDwgReferenceRoi} compareSheets={host.compareDwgReferenceSheets} onRegion={c.highlightDrawingRegion} readProgress={host.readDwgReferenceProgress} onProgress={c.displayDwgProgress}/>}</div>)}
    </div>
    {c.paired?<NativeTomoAIDxfCase attachments={s.attachments} draft={s.dxfCase} disabled={blocked} language={language} edit={c.editDxfCase}/>:<details><summary>{t("Model and source permissions","模型与资料权限")} · {s.settings.grants.text?t("Approved","已授权"):t("Not authorized","未授权")}</summary><fieldset>{(["text","images","derivedText","publicResearch","supervisorReview"] as const).filter(key=>(key!=="supervisorReview"||s.settings.mode==="professional")&&(!soleDwg||key!=="images"&&(!dwgConcept||key!=="derivedText"))).map(key=><label key={key}><span>{key==="text"?t("Send prompt to configured model","将请求发送给已配置模型"):key==="images"?t("Send selected reference images","发送所选参考图片"):key==="derivedText"?t("Send derived drawing text and coordinates (not raw drawing)","发送图纸派生文字及坐标（不发送原始图纸）"):key==="publicResearch"?t("Allow public research","允许公开资料检索"):t("Allow configured supervisor to review approved sources and actual native previews","允许已配置监督 Agent 审核已授权资料")}</span><input type="checkbox" checked={s.settings.grants[key]} disabled={blocked} onChange={e=>c.edit({grants:{...s.settings.grants,[key]:e.target.checked}})}/></label>)}</fieldset></details>}
    {c.selectionIssue&&<small role="status">{t("Selected edits require Quick mode, one loose native body, no attachments, and only text permission.","当前选择编辑需要快速模式、一个独立原生实体、不带附件、仅授权文字。")}</small>}
    {c.roleIssue&&<small role="status">{t("Choose a compatible model for each enabled role and image scope.","请选择适用于所启用角色及图像范围的模型。")}</small>}
    {c.drawingIssue&&<small role="status">{attachmentProblemMessage(c.drawingIssue,language)}</small>}
    <textarea aria-label={t("Modeling prompt","建模要求")} value={s.prompt} disabled={blocked} rows={4} onChange={e=>c.setPrompt(e.target.value)} onKeyDown={e=>{if(e.key==="Enter"&&(e.metaKey||e.ctrlKey)&&!e.nativeEvent.isComposing&&e.keyCode!==229){e.preventDefault();void c.send();}}} placeholder={t("Describe what to model or change…","描述要建模或修改的内容…")}/>
    <div className="native-tomoai__modes"><button type="button" disabled={c.sendBlocked} onClick={()=>void c.send()}>{c.paired?t("Start paired DXF case","开始 DXF 联合建模"):t("Send","发送")}</button>
    <button type="button" disabled={!host||!running||s.busy} onClick={()=>void c.runAction("cancel")}>{t("Stop","停止")}</button></div>
  </section>;
}
