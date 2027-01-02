import {CAMERA_BY_COMMAND} from "../../constants";
import {SUPER_LINE} from "../../../rhino/sketchSuperLine";
import {isSubdPrimitiveV2,isSubdOutputV2,nativeSubdBodyV2} from "../../exactSubdToolV2";
import {isExactControlCommandV2} from "../../exactControlEditToolV2";
import {beginSurfaceAnalysisOptionsV2,isSurfaceAnalysisCommandV2,surfaceAnalysisChoiceV2} from "../../surfaceAnalysisOptionsV2";
import {type captureExactLayerCreationV2,type ExactLayerCreationV2} from "../../exactLayerCreationV2";
import {exactSceneCommandRefusalV2,needsExactSceneGuardV2} from "../../exactSceneCommandGuardV2";
import {isOrderedBooleanNameV2} from "../../orderedBooleanV2";
import {isExactProjectPullV2} from "../../exactProjectPullToolV2";
import {isM2EditV2} from "../../m2NamesV2";
import {capturesExactExtraCurveLayerV2} from "../../exactExtraCurveToolV2";
import {isOrderedExactEdit} from "../../orderedExactEditV2";
import {isExactOrganizationNameV2} from "../../exactOrganizationV2";
import {exactPointDefinitionV2,keepsExplicitExactCurveV2} from "../../exactPointCatalogV2";
import {startExactPointCommandV2} from "../../exactPointCommandV2";
import {parseExactLinearArrayInlineV2,parseExactPolarArrayOptionsV2,startExactArrayV2} from "../../exactArrayToolV2";
import type { CommandLog } from "./commandContracts";
import { isModelCommandV2,type createWorkbenchFeaturePickerV2 } from "../../workbenchFeaturePickerV2";
import { isWorkbenchExportV2,parseWorkbenchExportV2 } from "../../workbenchExportOptionsV2";
import type { createExactInteractionSelectionV2 } from "../../exactInteractionSelectionV2";
import { resolveExactBatchSelectionV2 } from "../../exactBatchTargetsV2";
import {isExactSolidFeatureV2,isExactEdgeFeatureV2} from "../../exactSolidFeatureV2";
import {isExactSolidBatchFeatureV2} from "../../exactSolidBatchFeatureV2";
import {isExactSingleComponentCommandV2} from "../../exactSingleComponentToolV2";
import {isExactFaceCommandV2} from "../../exactFaceCommandToolV2";
import { isExactPrimitiveV2,type ExactPrimitiveNameV2 } from "../../exactPrimitiveV2";
import { isExactSurfaceFeatureV2 } from "../../exactSurfacePickToolV2";
import { isExactCurveConstructionV2 } from "../../exactCurveConstructionV2";
import type {useExactWorkbenchV2} from "../../useExactWorkbenchV2";
import { isExactCurveEditV2, isExactPickedCornerV2 } from "../../exactCurveEditV2";
import { exactFrameFromCPlaneV2,executeExactAppCurveV2,executeExactAppCommandV2,type createExactAppSessionV2,type PinnedPrimitiveOwnerV2 } from "../../exactAppSessionV2";
import { isExactCurveV2 } from "../../exactCurveV2";
import { pencilCoordinateInput, exactLineCoordinateV2,exactLineFromWorldPointsV2,isExplicitExactLineV2,prepareExactLineV2 } from "../../exactLineV2";
import { viewportInteractionProfile,viewportInteractionGeneration,isCurrentViewportGesture } from "../../../rhino/interactionPreference";
import { isExactJsonCommandDraft } from "../../../rhino/commandInputSanitize";
import { t } from "../../../i18n";
import { PRIMITIVE_KINDS } from "../../constants";
import { uid } from "../../sceneHelpers";
import type { DocumentStore } from "../../documentStore";
import type { LegacyCommandSnapshot,PendingExplicitEdit } from "./commandOwnership";
import type { RhinoOptionsState,InteractiveSessionState,CameraPreset } from "../../../types/blueprint";
import { effectiveCPlaneForPane,type CPlaneState } from "../../../viewport/cplane";
import type { createExactLineStartGateV2,useExactLineAppToolV2 } from "../../exactLineAppToolV2";
import type { useExactSolidPreviewV2 } from "../../useExactSolidPreviewV2";
import type { AppLanguage } from "../../../i18n/index";
import type { useExactContourV2 } from "../../exactContourAppV2";
import type { useExactMoveAppToolV2 } from "../../exactMoveAppToolV2";
import type { useExactAngleAppToolV2 } from "../../exactAngleAppToolV2";
import type { ParsedCommand } from "../../../rhino/commands";
import {projectSaveBarriersV2,typedLineQueuesV2,type TypedLineQueueV2} from "./typedLineQueueV2";

export interface RunParsedCommandV2Ports {
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  setSelectedMeshIds: React.Dispatch<React.SetStateAction<string[]>>;
  setSelectedCurveIds: React.Dispatch<React.SetStateAction<string[]>>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  interactiveSessionRef: React.MutableRefObject<InteractiveSessionState | null>;
  pendingExplicitEdits: React.MutableRefObject<Set<PendingExplicitEdit>>;
  cplaneRef: React.MutableRefObject<CPlaneState>&{readonly version?:number};
  projectNameRef: React.MutableRefObject<string>;
  log: CommandLog;
  exactV2: ReturnType<typeof createExactAppSessionV2>;
  exactSurface:Pick<ReturnType<typeof useExactWorkbenchV2>["exactSurface"],"start"|"cancel">;
  lineStartGate: ReturnType<typeof createExactLineStartGateV2>;
  primitiveGate: ReturnType<typeof createExactLineStartGateV2>;
  exactPicks: ReturnType<typeof createExactInteractionSelectionV2>;
  clearExactSelectionV2: () => void;
  featurePicker: ReturnType<typeof createWorkbenchFeaturePickerV2>;
  exactCurveEdit: Pick<ReturnType<typeof useExactWorkbenchV2>["exactCurveEdit"],"start"|"cancel"> & {finish?():unknown;retireOrdered?():boolean;control?:ReturnType<typeof import("../../exactControlEditToolV2").createExactControlEditToolV2>};
  viewV2: Parameters<typeof executeExactAppCommandV2>[5];
  solidTool: ReturnType<typeof useExactSolidPreviewV2>;
  exactArrayDraft?: ReturnType<typeof import("../../exactArrayDraftV2").createExactArrayDraftV2>;
  lang: AppLanguage;
  handleClearSubObject: () => void;
  exactEligible: () => boolean;
  exactContour: ReturnType<typeof useExactContourV2>;
  runExactPrimitiveV2: (name: ExactPrimitiveNameV2, raw: string, argsOnly: boolean, authorized?: (() => boolean) | undefined, pinned?:PinnedPrimitiveOwnerV2, creation?:ExactLayerCreationV2) => Promise<void | "closed" | "quarantined" | "rejected" | "published" | "unchanged">;
  lineLayerReady: () => boolean;
  captureLayerCreation?:(allowProvision?:boolean)=>ReturnType<typeof captureExactLayerCreationV2>;
  startExactPushPull?:(raw:string)=>boolean;
  readPane?:()=>CameraPreset; repaintPreview?:()=>void; paintNativePreview?:(ghost:import("../../m2ToolPortsV2").M2Ghost|undefined)=>void;
  exactMove: ReturnType<typeof useExactMoveAppToolV2>;
  exactAngle: ReturnType<typeof useExactAngleAppToolV2>;
  exactLine: Pick<ReturnType<typeof useExactLineAppToolV2>,"start">;
  exactSelectionCommand?: (name:string)=>boolean;
  deleteSelectedAnnotations?:()=>boolean;
  exactOrganization?: ReturnType<typeof import("../../exactOrganizationV2").useExactOrganizationV2>;
  openTextDialog?:()=>void;
  startProtectedSelection?: (name: import("../../protectedObjectPick").ProtectedObjectCommand) => void;
  setArraySession?: (session: InteractiveSessionState|null) => void;
  executeParsedBody: (parsed: ParsedCommand, pending?: PendingExplicitEdit | undefined, ownsAiSession?: (() => boolean) | undefined) => Promise<void>;
}

const directLineWrites=new WeakMap<()=>void,{
  owner:NonNullable<ReturnType<RunParsedCommandV2Ports["exactV2"]["active"]>>;
  base:NonNullable<ReturnType<RunParsedCommandV2Ports["exactV2"]["current"]>>;
}>();

/** Queue only self-contained world-coordinate Line intents behind a known
 * typed Line, acknowledged write or a live raw project Save; never hold or retry a CAS. */
function deferTypedLinePublication(ports:RunParsedCommandV2Ports,parsed:ParsedCommand,ownsAiSession?:()=>boolean):Promise<void>|undefined {
  const {exactV2,documentStore,rhinoOptionsRef,cplaneRef,exactPicks,interactiveSessionRef,lineStartGate,log}=ports;
  const key=lineStartGate?.reset,existing=key&&typedLineQueuesV2.get(key);
  if(ownsAiSession||parsed.inMacro||!isExplicitExactLineV2(parsed.spec.name,parsed.rawArgs)){
    if(existing?.active())key?.();
    return;
  }
  const units=rhinoOptionsRef.current.units;
  if(!prepareExactLineV2(parsed.rawArgs,units,"line-intent")){
    if(existing?.active())key?.();
    return;
  }
  if(existing?.active())return existing.add(parsed);
  const owner=exactV2.active(),base=exactV2.current?.(),controller=owner?.controller;
  const state=controller?.state?.();
  if(!key||!owner||!base||!controller||!state||interactiveSessionRef.current)return;
  const save=projectSaveBarriersV2.get(key);
  const saving=save?.sameDocument()&&!owner.engineering&&state.revision===base.revision&&
    (state.phase==="ready"||state.phase==="pending")?save:undefined;
  if(!saving&&state.phase!=="pending")return;
  const writing=directLineWrites.get(key),nextRevision=base.revision+1;
  const knownLine=state.revision===base.revision&&writing?.owner===owner&&
    writing.base.documentId===base.documentId&&writing.base.revision===base.revision;
  if(!saving&&!knownLine&&state.revision!==nextRevision)return;
  const captureLayer=()=>ports.captureLayerCreation?.(viewportInteractionProfile()==="rhino");
  const layer=captureLayer();
  // A shell provision has no stable native layer ID to pin across publication.
  if(layer?.kind!=="ready"||!layer.current()||layer.authored&&!layer.surfaceOutput)return;
  const ticket=lineStartGate.request(),session=documentStore.session,workspaceRevision=documentStore.revision;
  const generation=viewportInteractionGeneration(),plane=cplaneRef.current,planeVersion=cplaneRef.version;
  const pane=ports.readPane?.(),selection=exactPicks.version;
  const stillCurrent=()=>ticket()&&documentStore.session===session&&documentStore.revision===workspaceRevision&&
    exactV2.active()===owner&&rhinoOptionsRef.current.units===units&&cplaneRef.current===plane&&cplaneRef.version===planeVersion&&
    ports.readPane?.()===pane&&exactPicks.version===selection&&!interactiveSessionRef.current&&isCurrentViewportGesture(generation);
  let next=saving?base.revision:nextRevision,waiting=0;
  // Checkpoint releases the controller before validating/download of the
  // prepared project finishes. Replaying on its ready event would race Save.
  // The raw Save error is still reported by its caller. Whether a later
  // Line can write is decided by the same ready-owner/revision fences.
  let tail=saving ? saving.settled.then(()=>true) : new Promise<boolean>(resolve=>{
    const settled=()=>{
      const state=controller.state();
      if(state.phase==="pending")return;
      release();
      // A known in-flight Line may have been refused without a write.
      if(knownLine&&state.phase==="ready"&&state.revision===base.revision&&controller.canSave())
        next=base.revision;
      resolve(true);
    };
    const release=controller.subscribeState(settled);
    settled();
  });
  const queue:TypedLineQueueV2={active:ticket,add(intent){
    waiting++;
    tail=tail.then(async previous=>{
      const lease=exactV2.current();
      if(!previous||!stillCurrent()||lease?.documentId!==base.documentId||lease.revision!==next||!controller.canSave()){
        log("info","Line: queued coordinates cancelled; document or drawing context changed. No geometry changed.");return false;
      }
      const target=captureLayer();
      if(target?.kind!=="ready"||!target.current()||target.authored!==layer.authored||target.surfaceOutput?.layer!==layer.surfaceOutput?.layer){
        log("info","Line: queued coordinates cancelled; the active layer changed. No geometry changed.");return false;
      }
      await runParsedCommandV2(ports,intent,undefined,ticket);
      const after=exactV2.current();
      if(after?.documentId!==base.documentId||!controller.canSave()||
        (after.revision!==next&&after.revision!==next+1))return false;
      // Keep subsequent independent intents after a confirmed no-write
      // refusal; the refused intent itself is never retried.
      next=after.revision;return true;
    }).catch(()=>{
      log("error","Line queue stopped. Check the current document before retrying.");return false;
    }).finally(()=>{
      if(--waiting===0&&typedLineQueuesV2.get(key)===queue)typedLineQueuesV2.delete(key);
    });
    return tail.then(()=>undefined);
  }};
  typedLineQueuesV2.set(key,queue);
  return queue.add(parsed);
}

export async function runParsedCommandV2(ports: RunParsedCommandV2Ports, parsed: ParsedCommand, ownsAiSession?: () => boolean, queuedLine?:()=>boolean) {
  const {
    documentStore, rhinoOptionsRef, setSelectedMeshIds, setSelectedCurveIds, selectedMeshIdsRef,
    selectedCurveIdsRef, interactiveSessionRef, pendingExplicitEdits, cplaneRef, projectNameRef, log,
    exactV2, exactSurface, lineStartGate, primitiveGate, exactPicks, clearExactSelectionV2,
    featurePicker, exactCurveEdit, viewV2, solidTool, lang, handleClearSubObject, exactEligible,
    exactContour, runExactPrimitiveV2, lineLayerReady, exactMove, exactAngle, exactLine,
    executeParsedBody,
  } = ports;
  if (ownsAiSession?.() === false) return;
  if(parsed.spec.name==="Delete"&&!parsed.rawArgs.trim()&&!ownsAiSession&&ports.deleteSelectedAnnotations?.())return;
  const deferred=!queuedLine&&deferTypedLinePublication(ports,parsed,ownsAiSession);
  if(deferred)return deferred;
  if(needsExactSceneGuardV2(parsed.spec.name)){const refusal=exactSceneCommandRefusalV2(parsed.spec.name,parsed.rawArgs,{rhino:viewportInteractionProfile()==="rhino",activeOwner:!!exactV2.active?.(),eligibleBlank:exactEligible(),view:documentStore.getKernelReadProjectionV2?.()});
    if(refusal){log("info",refusal);return;}}
  const subdRevolve=parsed.spec.name==="Revolve"&&/(?:^|\s)_?(?:Output=)?SubD(?:\s|$)/i.test(parsed.rawArgs);
  const name=subdRevolve?"SubDRevolve":parsed.spec.name,locked=exactV2.locked();
  const picks=name==="ExtractSrf"?exactPicks?.get?.():undefined,extractView=name==="ExtractSrf"?documentStore.getKernelReadProjectionV2?.():undefined;
  const extractPicks=picks?.subObjects??(picks?.body?[picks.body.pick]:picks?.group?.bodies??[]);
  const subdExtract=name==="ExtractSrf"&&(extractPicks.some(p=>nativeSubdBodyV2(extractView,p.bodyId))||
    (!extractPicks.length&&!!extractView?.caches.length&&extractView.caches.every(c=>nativeSubdBodyV2(extractView,c.bodyId))));
  const raw=subdRevolve?parsed.rawArgs.replace(/(?:^|\s)_?(?:Output=)?SubD(?:\s|$)/i," ").trim():subdExtract&&!/_?SubD\b/i.test(parsed.rawArgs)?"_SubD "+parsed.rawArgs:parsed.rawArgs;
  if(name==="Text"&&!raw.trim()&&!parsed.scriptedText&&!parsed.inMacro&&!ownsAiSession&&ports.openTextDialog){ports.openTextDialog();return;}
  if(exactV2.active()&&isExactControlCommandV2(name)){
    if(parsed.inMacro||ownsAiSession){log("info",name+": use the native viewport command.");return;}
    if(name!=="PointsOff"){solidTool.cancel();featurePicker.cancel(false);exactSurface.cancel(false);if(!exactCurveEdit.control?.active())exactCurveEdit.cancel(false);}
    const readFrame=()=>exactFrameFromCPlaneV2(effectiveCPlaneForPane(cplaneRef.current,ports.readPane?.()));
    const readPoints=(view:import("../../kernelReadProjectionV2").KernelReadProjectionV2)=>{
      const selected=exactPicks.get();
      return selected.view===view?selected.group?.points??[]:[];
    };
    exactCurveEdit.control?.start(name,raw,rhinoOptionsRef.current.units,exactFrameFromCPlaneV2(cplaneRef.current).normal,readFrame,readPoints);
    return;
  }
  if(["Move","Rotate","Scale","SetPt"].includes(name)&&exactCurveEdit.control?.text(name+" "+raw))return;
  if(Object.prototype.hasOwnProperty.call(CAMERA_BY_COMMAND,name)&&exactCurveEdit.control?.passivePointsOn?.())
    return executeParsedBody(parsed,undefined,ownsAiSession);
  exactCurveEdit?.control?.cancel(false);

  if(isSurfaceAnalysisCommandV2(name)){
    const choice=surfaceAnalysisChoiceV2(name,raw),setSession=ports.setArraySession;
    if(choice&&choice!=="Off"&&!parsed.inMacro&&!ownsAiSession&&!interactiveSessionRef.current&&setSession){
      beginSurfaceAnalysisOptionsV2(choice,{session:()=>interactiveSessionRef.current,setSession,
        apply(next){void executeParsedBody({...parsed,rawArgs:next,hasExplicitArgs:true})
          .catch(()=>log("info","Could not update surface analysis."));},
        report:message=>log("info",message)});
    }
    await executeParsedBody(parsed,undefined,ownsAiSession);
    return;
  }
  // Standalone creation always captures a real native layer when one exists.
  const analyticCreation=(name==="ExtrudeCrv"||name==="Loft"||name==="PlanarSrf")&&/^\s*\{/.test(raw);
  const curveBooleanCreates=locked&&name==="CurveBoolean";
  const projectsToFaces=locked&&isExactProjectPullV2(name);
  const independent=curveBooleanCreates||projectsToFaces||name===SUPER_LINE||isSubdOutputV2(name,raw)||!!exactPointDefinitionV2(name)||isExactCurveV2(name)||isExactPrimitiveV2(name)||name==="Line"||name==="ExtrudeContour"||["ExtrudeCrv","ExtrudeCrvSolid","PlanarSrf","Loft","Sweep1","Sweep2","Heightfield"].includes(name);
  const provisionPrimitive=["Line","Point","Points","Polyline","Curve","Rectangle","Circle","Arc","ArcCenter","Box"].includes(name);
  const creation=independent?ports.captureLayerCreation?.(provisionPrimitive&&viewportInteractionProfile()==="rhino"):undefined;
  if(creation?.kind==="rejected"){log("info",name+": "+creation.reason);return;}
  if(independent&&documentStore.getKernelReadProjectionV2?.()?.documentGraph?.status==="ready"&&!creation){
    log("info",name+": choose a current native layer and try again.");return;
  }
  const layerCurrent=()=>creation?.current()??lineLayerReady();
  const effectivePlane=(pane?:CameraPreset)=>effectiveCPlaneForPane(cplaneRef.current,pane??ports.readPane?.()??"perspective");
  if(name==="Box"&&!raw.trim()&&!parsed.inMacro&&!ownsAiSession&&
    interactiveSessionRef.current?.commandName==="Box"&&interactiveSessionRef.current.pickedPoints.length===0)return;
  primitiveGate.reset();
  featurePicker.cancel(false);
  const rhino=viewportInteractionProfile()==="rhino";
  exactCurveEdit.retireOrdered?.();
  const pencil=(name===SUPER_LINE||(!rhino&&name==="Line"))&&!raw.trim()&&!parsed.inMacro&&!ownsAiSession;
  if(pencil){
    const ticket=lineStartGate.request(), epoch=viewportInteractionGeneration(), doc=documentStore.session;
    const current=()=>ticket()&&doc===documentStore.session&&isCurrentViewportGesture(epoch)&&layerCurrent();
    const ready=exactV2.active();
    if(ready){if(current())exactLine.start(creation,true);return;}
    // The first browser pick can arrive while the WASM worker is starting.
    // Buffer input only. Geometry is always submitted by the live session.
    const queue:import("../../types").Pt[]=[];
    const plane=cplaneRef.current;
    let waiting:InteractiveSessionState|undefined;
    if(ports.setArraySession&&!interactiveSessionRef.current&&exactEligible()){
      const arm=()=>{
        const first=queue[queue.length-1];
        waiting={commandName:"Line",stepIndex:first?1:0,options:{},sketchPencil:true,
          prompt:first?"SuperLine: next point":"SuperLine: start point",
          pickedPoints:first?[[...first]]:[],canFinishWithEnter:false,selectedTargetIds:[],sourceCurve:null,
          pickConstraint:{kind:"cplane"},viewportPointFrame:{plane,preset:"perspective",basePlane:plane,anyPane:true},
          exactDocumentPoint(point,source){
            if(!waiting||source?.session!==waiting||source.generation!==epoch||!current())return;
            queue.push([...point]);arm();
          },
          exactDocumentText(text){
            if(!text.trim()){lineStartGate.reset();ports.setArraySession?.(null);return true;}
            const parsed=exactLineCoordinateV2(pencilCoordinateInput(text),rhinoOptionsRef.current.units,first);
            if("error" in parsed)log("info",parsed.error);else{queue.push(parsed.point);arm();}
            return true;
          },
          exactPencilReset(){if(!queue.length)return false;queue.length=0;arm();return true;},
        };
        ports.setArraySession?.(waiting);
      };
      arm();
    }
    const owner=await exactV2.ensure(()=>current()&&(!!exactV2.active()||exactEligible()));
    if(waiting&&interactiveSessionRef.current!==waiting)return;
    if(waiting)ports.setArraySession?.(null);
    if(owner&&owner===exactV2.active()&&current()&&plane===cplaneRef.current)exactLine.start(creation,true,queue);
    else if(ticket())log("info","SuperLine: open an editable exact model to draw.");
    return;
  }
  if(name==="PushPull"&&exactV2.active()&&!parsed.inMacro&&!ownsAiSession&&ports.startExactPushPull){
    solidTool.cancel();exactSurface.cancel(false);exactCurveEdit.cancel(false);
    if(!ports.startExactPushPull(raw))log("info","PushPull: click an editable face in a model viewport.");
    return;
  }
  if(exactV2.active()&&!ownsAiSession&&ports.exactSelectionCommand?.(name))return;
  const m2Create=name==="Sphere"||name==="Heightfield"||isSubdPrimitiveV2(name);
  const layerOutput=curveBooleanCreates||projectsToFaces||m2Create||isSubdOutputV2(name,raw);
  // A blank SketchUp-profile workspace can author the same native SubD
  // cage. Interaction profile is not a reason to create a legacy mesh.
  const blankSubd=isSubdPrimitiveV2(name)&&!locked&&exactEligible();
  if((isM2EditV2(name,raw)||isOrderedBooleanNameV2(name))&&(locked||blankSubd||rhino&&(exactEligible()||m2Create))){
    solidTool.cancel();exactSurface.cancel(false);exactCurveEdit.cancel(false);
    if((!rhino&&!locked&&!blankSubd)||parsed.inMacro||ownsAiSession||interactiveSessionRef.current){log("info",name+": use standalone exact viewport input.");return;}
    if(layerOutput&&!layerCurrent()){log("info",name+": choose a writable layer and try again.");return;}
    const plane=cplaneRef.current,units=rhinoOptionsRef.current.units,session=documentStore.session,epoch=viewportInteractionGeneration(),ticket=primitiveGate.request();
    const allowed=()=>ticket()&&(!layerOutput||layerCurrent())&&session===documentStore.session&&plane===cplaneRef.current&&units===rhinoOptionsRef.current.units&&isCurrentViewportGesture(epoch);
    if(!locked){
      if(!m2Create||!exactEligible()){log("info",name+": select geometry in a writable exact document first.");return;}
      if(isSubdPrimitiveV2(name)&&exactV2.blankEpoch()){
        const revision=documentStore.revision,planeVersion=cplaneRef.version;
        const chart=(pane?:CameraPreset)=>exactFrameFromCPlaneV2(effectivePlane(pane));
        exactCurveEdit.start(name,raw,units,chart(),()=>allowed()&&exactEligible()&&
          documentStore.revision===revision&&cplaneRef.version===planeVersion,creation,chart);
        return;
      }
      if(!await exactV2.ensure(()=>allowed()&&exactEligible())||!allowed())return;
    }
    if(allowed()){
      // Extra curve commands can create objects, but Match and Connect may also edit
      // in place. Capture a real output layer without gating those edits.
      const curveLayer=locked&&capturesExactExtraCurveLayerV2(name)?ports.captureLayerCreation?.():undefined;
      const frame=exactFrameFromCPlaneV2(layerOutput||name==="SetPt"||name==="ProjectToCPlane"?effectivePlane():plane);
      const outputLayer=layerOutput?creation:curveLayer?.kind==="ready"?curveLayer:undefined;
      if(projectsToFaces)exactCurveEdit.start(name,raw,units,frame,allowed,outputLayer,pane=>exactFrameFromCPlaneV2(effectivePlane(pane)));
      else exactCurveEdit.start(name,raw,units,frame,allowed,outputLayer);
    }
    return;
  }
  if(locked&&name==="Explode"&&ports.exactOrganization?.hasExplodableOrganization()){
    await ports.exactOrganization.run(parsed,ownsAiSession,()=>{
      const plane=cplaneRef.current,units=rhinoOptionsRef.current.units,session=documentStore.session,epoch=viewportInteractionGeneration();
      exactCurveEdit.start(name,raw,units,exactFrameFromCPlaneV2(plane),()=>session===documentStore.session&&plane===cplaneRef.current&&units===rhinoOptionsRef.current.units&&isCurrentViewportGesture(epoch));
      void exactCurveEdit.finish?.();
    });return;
  }
  if (locked && isOrderedExactEdit(name) && !(name==="Split"&&raw.trim())) {
    solidTool.cancel();exactSurface.cancel(false);exactCurveEdit.cancel(false);
    if(!parsed.inMacro&&!ownsAiSession&&!interactiveSessionRef.current){
      const plane=cplaneRef.current,units=rhinoOptionsRef.current.units,session=documentStore.session,epoch=viewportInteractionGeneration();
      const chart=name==="Offset"?effectivePlane():plane;
      exactCurveEdit.start(name,raw,units,exactFrameFromCPlaneV2(chart),()=>session===documentStore.session&&
        plane===cplaneRef.current&&units===rhinoOptionsRef.current.units&&isCurrentViewportGesture(epoch));
    }else log("info",name+": use standalone Rhino viewport input. No geometry changed.");
    return;
  }
  if(rhino&&!locked&&name==="Split"&&!raw.trim()){
    log("info","Split: select an exact object in a Rust document first.");return;
  }
  if(locked&&isExactOrganizationNameV2(name)){
    if(ports.exactOrganization)await ports.exactOrganization.run(parsed,ownsAiSession);
    else log("info",name+": exact document tools are unavailable. No state changed.");
    return;
  }
  if (name==="ShowSelected" || name==="UnlockSelected") {
    if (!parsed.inMacro&&!ownsAiSession&&!raw.trim()&&ports.startProtectedSelection) ports.startProtectedSelection(name);
    else log("info",name+": use the standalone Rhino viewport selection. No state changed.");
    return;
  }
  if(locked&&isExactPickedCornerV2(name)){
    solidTool.cancel();exactSurface.cancel(false);
    if(!parsed.inMacro&&!ownsAiSession&&!interactiveSessionRef.current)
      exactCurveEdit.start(name,raw,rhinoOptionsRef.current.units,exactFrameFromCPlaneV2(cplaneRef.current));
    else log("info",name+": use standalone Rhino viewport picks to choose the retained sides. No geometry changed.");
    return;
  }
  const pointDefinition=exactPointDefinitionV2(name);
  if(pointDefinition&&(rhino||locked)&&!keepsExplicitExactCurveV2(name,raw)){
    solidTool.cancel();exactSurface.cancel(false);exactCurveEdit.cancel(false);
    const captured=creation;
    if(parsed.inMacro||ownsAiSession||!ports.setArraySession||!(locked||exactEligible())||!(captured?.current()??lineLayerReady())){
      log("info",name+": use standalone exact Rhino input on a supported writable layer. No geometry changed.");
      return;
    }
    const units=rhinoOptionsRef.current.units,plane=cplaneRef.current,epoch=viewportInteractionGeneration();
    const session=documentStore.session,revision=documentStore.revision;
    startExactPointCommandV2(pointDefinition,{
      name,raw,context:{id:uid(name.startsWith("Plane")||name==="SrfPt"||isExactPrimitiveV2(name)||["Torus","NurbsTorus","NurbsSphere","Tube","TCone","Pyramid","TruncatedPyramid","Ellipsoid","Paraboloid"].includes(name)?"body":name==="Point"||name==="Points"?"point":"curve"),plane,units},
      operation:exactV2,eligible:exactEligible,session:()=>interactiveSessionRef.current,creation:captured,readPane:ports.readPane,repaintPreview:ports.repaintPreview,paintNativePreview:ports.paintNativePreview,
      current:()=>documentStore.session===session&&documentStore.revision===revision&&cplaneRef.current===plane&&
        rhinoOptionsRef.current.units===units&&isCurrentViewportGesture(epoch)&&(captured?.current()??lineLayerReady()),
      setSession:ports.setArraySession,log,
    });
    return;
  }
  if(locked && (name==="Array" || name==="ArrayLinear" || name==="ArrayPolar")){
    solidTool.cancel(); exactSurface.cancel(false); exactCurveEdit.cancel(false);
    const polar=name==="ArrayPolar"?parseExactPolarArrayOptionsV2(raw,rhinoOptionsRef.current.units):undefined;
    if(typeof polar==="string"){log("info",polar);return;}
    const inline=name==="ArrayLinear"?parseExactLinearArrayInlineV2(raw,rhinoOptionsRef.current.units):undefined;
    if(typeof inline==="string"){log("info",inline);return;}
    if((raw.trim()&&!polar&&!inline)||parsed.inMacro||ownsAiSession||!ports.setArraySession||interactiveSessionRef.current){
      log("info",name+": use standalone viewport picks; ArrayPolar may specify Count, Angle, and Axis. No geometry changed.");return;
    }
    const readPlane=name==="Array"?effectivePlane:()=>cplaneRef.current;
    const ready=startExactArrayV2(name,viewV2,exactPicks.get,exactV2,readPlane,log,
      {Axis:polar?.Axis,draft:ports.exactArrayDraft,inlineLinear:inline,inlinePolar:polar&&(polar.count!==undefined||polar.angle!==undefined)?polar:undefined,readUnits:()=>rhinoOptionsRef.current.units,
        readView:documentStore.getKernelReadProjectionV2,
        readAuthority:()=>({selectionVersion:exactPicks.version,planeVersion:cplaneRef.version??0})});
    if(ready.session) ports.setArraySession(ready.session);
    log("info",ready.logMessage??ready.session?.prompt??name);
    return;
  }
  if(locked && (isModelCommandV2(name)||isWorkbenchExportV2(name))){
    solidTool.cancel();exactSurface.cancel(false);exactCurveEdit.cancel(false);
    if(isModelCommandV2(name)){
      if(parsed.inMacro||ownsAiSession)log("info",name+": "+t(lang,"feature.manual"));
      else featurePicker.start(name,raw,rhinoOptionsRef.current.units);
      return;
    }
    const options=parseWorkbenchExportV2(name,raw);
    if(!options){log("error",name+": "+t(lang,name==="Export3DM"||name==="ExportNative3DM"?"feature.3dmArgs":"feature.exportArgs"));return;}
    const owner=exactV2.active(),lease=exactV2.current();
    const selection=exactPicks.get();
    try {
      const {exportExactExchangeV2}=await import("../../exactExchangeV2");
      const live=exactV2.current();
      if(!owner||!lease||owner!==exactV2.active()||lease.documentId!==live?.documentId||lease.revision!==live?.revision||ownsAiSession?.()===false)return;
      let exportOptions:import("../../exactExchangeV2").ExactExportOptionsV2=options;
      if("geometry" in options && options.geometry==="model" && name!=="ExportCAD"){
        if(options.selectedOnly){
          if(!selection.view){log("error","ExportDXF: nothing selected. No file was written.");return;}
          const binding=viewV2;
          const batch=exactPicks.get()===selection&&binding?.view===documentStore.getKernelReadProjectionV2()&&
            resolveExactBatchSelectionV2(selection,binding);
          if(!batch){log("error","ExportDXF: selection is stale or not an editable whole object. No file was written.");return;}
          exportOptions=Object.assign({},options,{ids:batch.targets.map(t=>t.id)});
        } else if(selection.view && options.selectedOnly===undefined){
          const binding=viewV2;
          const batch=exactPicks.get()===selection&&binding?.view===documentStore.getKernelReadProjectionV2()&&
            resolveExactBatchSelectionV2(selection,binding);
          if(batch) exportOptions=Object.assign({},options,{ids:batch.targets.map(t=>t.id)});
        }
      }
      const result=await exportExactExchangeV2(exactV2,exportOptions,projectNameRef.current,lang);
      const detail=result.ok?t(lang,result.delivery==="savedVerified"?"feature.savedVerified":"feature.downloadRequested")+": "+result.filename
        :result.code==="saveCancelled"?t(lang,"feature.saveCancelled"):options.format==="3dm"&&result.code==="nativeDocumentGraphRequired"
        ?t(lang,"feature.nativeGeometry"):result.message;
      log(result.ok?"result":result.code==="saveCancelled"?"info":"error",name+": "+detail);
    }catch{log("error",name+": "+t(lang,"feature.exportFailure"));}
    return;
  }
  if(locked&&(isExactCurveConstructionV2(name)||name==="ExtrudeCrvSolid")&&!isExactJsonCommandDraft(name+" "+raw)){
    solidTool.cancel();exactCurveEdit.cancel(false);
    if(parsed.inMacro||ownsAiSession||name==="ExtrudeCrvSolid"&&raw.trim())log("info",name+": use a standalone viewport curve pick.");
    else exactSurface.start(name,raw,rhinoOptionsRef.current.units,exactFrameFromCPlaneV2(effectivePlane()),creation);
    return;
  }
  if(name==="ExtrudeCrvSolid"){log("info",name+": use a writable exact Rhino document with a closed planar curve.");return;}
  if(!isExactSolidFeatureV2(name))solidTool.cancel(); if(locked&&isExactSurfaceFeatureV2(name)&&!isExactJsonCommandDraft(name+" "+raw)){exactCurveEdit.cancel(false);if(!parsed.inMacro&&!ownsAiSession)exactSurface.start(name,raw,rhinoOptionsRef.current.units,exactFrameFromCPlaneV2(effectivePlane()),creation);else log("info","Exact "+name+" needs ordered viewport picks, not a macro.");return;} if(!locked&&(name==="PlanarSrf"||name==="Loft")&&!isExactJsonCommandDraft(name+" "+raw)&&viewportInteractionProfile()==="rhino"&&exactEligible()){log("info","Exact "+name+": draw or select exact curves first. No geometry changed.");return;} exactSurface.cancel(false); if(locked&&isExactCurveEditV2(name)){if(!parsed.inMacro&&!ownsAiSession)exactCurveEdit.start(name,raw,rhinoOptionsRef.current.units,exactFrameFromCPlaneV2(cplaneRef.current));else log("info","Exact "+name+" needs ordered viewport picks, not a macro.");return;} exactCurveEdit.cancel(false); if(isExactCurveV2(name)&&(locked||viewportInteractionProfile()==="rhino"&&exactEligible())){const plane=cplaneRef.current,units=rhinoOptionsRef.current.units,session=documentStore.session,rev=documentStore.revision;return executeExactAppCurveV2(exactV2,name,raw,units,effectivePlane(),uid("curve"),exactEligible,()=>documentStore.session===session&&documentStore.revision===rev&&cplaneRef.current===plane&&rhinoOptionsRef.current.units===units&&layerCurrent()&&!interactiveSessionRef.current&&ownsAiSession?.()!==false,log,creation);} if(locked&&name==="Delete"&&!raw.trim()&&!parsed.inMacro&&!ownsAiSession){
    const snapshot=exactPicks.get(),owner=exactV2.active(),lease=exactV2.current(),view=documentStore.getKernelReadProjectionV2();
    const components=snapshot.subObjects??(snapshot.body?.intent==="subObject"
      ?[...(snapshot.body.previous?[snapshot.body.previous]:[]),snapshot.body.pick]:[]);
    if(components.length){
      if(!owner||!lease||!viewV2||!view||view!==snapshot.view||view!==viewV2.view||
        view.documentId!==lease.documentId||view.revision!==lease.revision||components.some(p=>!viewV2.owns?.(p))){
        log("info",lang==="zh-CN"?"请重新选择可编辑的面或共面分界边。":"Delete: select the editable faces or divider again.");return;
      }
      if(snapshot.group||snapshot.curve||snapshot.drawingOccurrences?.length){
        log("info",lang==="zh-CN"?"请将子物体与完整物体分别选择后删除。":"Delete: select faces or a divider separately from whole objects.");return;
      }
      const pick=components[0]!;
      const faceOnly=components.every(p=>p.kind==="face");
      if(!faceOnly&&(components.length!==1||pick.kind!=="edge")){
        log("info",lang==="zh-CN"?"请选择面或一条共面分界边；不能独立删除 B-Rep 顶点。":"Delete: select faces or one coplanar divider; deleting a B-Rep vertex is not a valid standalone edit.");return;
      }
      // SketchUp has a native inner-rim insert command. Rhino and multiple
      // selected faces instead remove exactly the chosen B-Rep faces.
      const command=faceOnly
        ? !rhino&&components.length===1
          ? {type:"erase_insert",target:{body:pick.bodyId,face:pick.id}}
          : {type:"remove_faces",targets:components.map(p=>({body:p.bodyId,face:p.id}))}
        : {type:"heal_edge",target:{body:pick.bodyId,edge:pick.id}};
      let result=await owner.controller.execute(lease,command);
      // A rejected insert is not a committed edit; a normal selected surface
      // may still be removed using the exact face command, never its parent.
      if(command.type==="erase_insert"&&result.kind==="rejected"&&result.message?.includes("face enclosed by an inner rim")&&exactPicks.get()===snapshot){
        result=await owner.controller.execute(lease,{type:"remove_faces",targets:[{body:pick.bodyId,face:pick.id}]});
      }
      if(result.kind==="published"){
        if(exactPicks.get()===snapshot)clearExactSelectionV2();
        log("result",faceOnly?(lang==="zh-CN"?"已删除选中面，可撤销。":"Deleted the selected face(s). Undo restores them."):(lang==="zh-CN"?"已删除分界边并合并共面。":"Removed divider and healed coplanar faces."));
      }else log("info",result.kind==="rejected"&&result.message||"Delete: the selected topology cannot be removed without an invalid body.");
      return;
    }
    const targets=view&&view===viewV2?.view?resolveExactBatchSelectionV2(snapshot,viewV2)?.targets:undefined;
    if(!targets||!owner||!lease||snapshot.view?.documentId!==lease.documentId||snapshot.view?.revision!==lease.revision){
      log("info",lang==="zh-CN"?"删除：请选择可编辑的精确实体或曲线。":"Delete: select editable exact bodies or curves.");return;
    }
    const result=await owner.controller.execute(lease,{type:"remove_batch",targets});
    if(result.kind==="published"){
      if(exactPicks.get()===snapshot)clearExactSelectionV2();
      log("result",lang==="zh-CN"?`已删除 ${targets.length} 个精确对象，可撤销。`:targets.length===1?"Deleted 1 exact object. Undo restores it.":`Deleted ${targets.length} exact objects. Undo restores them.`);
    }else log("error",result.kind==="rejected"?"Delete: "+(result.message??result.code):"Delete: exact transaction not confirmed.");
    return;
  }
  if(locked&&(name==="Move"||exactMove.accepts(name))){
    if(parsed.inMacro||ownsAiSession){
      log("info",name+": start a standalone exact Rhino command. No geometry changed.");
    }else if(raw.trim()){
      const tokens=raw.trim().split(/\s+/);
      const startOptions:Record<string,string>={};
      let onlyToggles=name!=="Move"&&name!=="Copy"&&tokens.length>0;
      for(const token of tokens){
        const copy=/^(?:_)?copy\s*=\s*(yes|no)$/i.exec(token)?.[1];
        const ref=name==="Scale1D"?/^(?:_)?reference\s*=\s*(point|factor)$/i.exec(token)?.[1]:undefined;
        if(copy&&!("Copy" in startOptions))startOptions.Copy=copy.toLowerCase()==="yes"?"Yes":"No";
        else if(ref&&!("Reference" in startOptions))startOptions.Reference=ref.toLowerCase()==="factor"?"Factor":"Point";
        else{onlyToggles=false;break;}
      }
      if(onlyToggles)exactMove.start(name,startOptions);
      else await exactMove.explicit(name,raw);
    }else exactMove.start(name);
    return;
  }
  if(name==="ExtrudeContour")return exactContour.start(raw,!!parsed.inMacro||!!ownsAiSession); if(isExactPrimitiveV2(name))return runExactPrimitiveV2(name,raw,!!parsed.inMacro||!!ownsAiSession,ownsAiSession,undefined,creation).then(()=>{});
  if(locked&&(isExactEdgeFeatureV2(name)||isExactSolidBatchFeatureV2(name)||isExactFaceCommandV2(name)||name==="Pipe"||(isExactSingleComponentCommandV2(name)&&!parsed.inMacro&&!ownsAiSession))){
    solidTool.cancel();exactSurface.cancel(false);exactCurveEdit.cancel(false);
    if(parsed.inMacro||ownsAiSession||interactiveSessionRef.current){
      log("info",name+": use the native Rhino selection and preview.");return;
    }
    const plane=cplaneRef.current,units=rhinoOptionsRef.current.units,session=documentStore.session,epoch=viewportInteractionGeneration(),ticket=primitiveGate.request();
    const allowed=()=>ticket()&&session===documentStore.session&&plane===cplaneRef.current&&units===rhinoOptionsRef.current.units&&isCurrentViewportGesture(epoch);
    if(allowed())exactCurveEdit.start(name,raw,units,exactFrameFromCPlaneV2(effectivePlane()),allowed);
    return;
  }
  if(locked&&(name==="Angle"||name==="Distance")&&!raw.trim()&&!parsed.inMacro&&!ownsAiSession)return exactAngle.start(name);
  if(locked&&name==="SelNone"){handleClearSubObject();selectedMeshIdsRef.current=[];selectedCurveIdsRef.current=[];setSelectedMeshIds([]);setSelectedCurveIds([]);log("info","SelNone: selection cleared.");return;}
  if(locked&&name==="ClearUndo"){log("info","ClearUndo: native exact session history cannot be cleared while the document is open.");return;}
  if(locked&&/^(SubDExtrude|ExtrudeSubD|Bevel|SubDBevel|Bridge|SubDCrease|ToSubD|QuadRemesh)$/.test(name)){
    log("info",`${name}: not yet available in exact native documents. No geometry changed.`);return;
  }
  const exactLineArgs=isExplicitExactLineV2(name,raw)&&exactEligible(),bareLine=name==="Line"&&!raw.trim()&&!parsed.inMacro&&!ownsAiSession&&viewportInteractionProfile()==="rhino"&&(locked||exactEligible());
  let exactAuthorized=analyticCreation?()=>layerCurrent()&&ownsAiSession?.()!==false:ownsAiSession,layerCreation:ExactLayerCreationV2|undefined=creation;
  if(name==="Line"&&(locked||exactLineArgs||bareLine)){
    const captured=creation;
    layerCreation=captured;
    if(!(layerCreation?.current()??lineLayerReady())){log("info","Exact Line requires a writable exact layer. No geometry changed.");return;}
    const ticket=queuedLine??lineStartGate.request(),doc=documentStore.session,epoch=viewportInteractionGeneration(),revision=documentStore.revision,units=rhinoOptionsRef.current.units;
    exactAuthorized=()=>ticket()&&ownsAiSession?.()!==false&&doc===documentStore.session&&isCurrentViewportGesture(epoch)&&revision===documentStore.revision&&units===rhinoOptionsRef.current.units&&(layerCreation?.current()??lineLayerReady());
    if(bareLine){
      const activeOwner=exactV2.active();
      if(activeOwner){exactLine.start(layerCreation);return;}
      // Fresh canvas: arm a synchronous 2-point Line session immediately so a fast first click is never swallowed while exactV2 boots.
      if(ports.setArraySession&&!interactiveSessionRef.current){
        const plane=cplaneRef.current;
        const quickLineDef:import("../../exactPointCommandV2").ExactPointDefinitionV2={
          start:(_raw,ctx)=>{
            const make=(points:import("../../types").Pt[]):import("../../exactPointCommandV2").ExactPointDraftV2=>({
              prompt:points.length?"End of line:":"Start of line:",
              points,
              options:{},
              canFinish:false,
              planePolicy:"free",
              pickConstraint:{kind:"cplane"},
              preview:pt=>points.length===1&&pt.every(Number.isFinite)
                ?{curves:[],meshes:[],markers:[points[0]],guideLines:[{from:points[0],to:pt,dashed:true}]}
                :null,
              step(input){
                if(input.kind==="finish")return {error:points.length?"End of line:":"Start of line:"};
                const parsed=input.kind==="text"?exactLineCoordinateV2(input.text,ctx.units,points[0]):{point:input.point};
                if("error" in parsed)return parsed;
                if(!parsed.point.every(Number.isFinite))return {error:points.length?"End of line:":"Start of line:"};
                if(!points.length)return make([[...parsed.point]]);
                const a=points[0],b=parsed.point;
                const cmd=exactLineFromWorldPointsV2({x:a[0],y:a[1],z:a[2]},{x:b[0],y:b[1],z:b[2]},ctx.id);
                return cmd?{command:cmd}:{error:"Line: choose a different valid end point."};
              },
            });
            return make([]);
          },
        };
        startExactPointCommandV2(quickLineDef,{
          name:"Line",raw:"",context:{id:uid("curve"),plane,units},
          operation:exactV2,eligible:exactEligible,session:()=>interactiveSessionRef.current,creation:captured,
          readPane:ports.readPane,repaintPreview:ports.repaintPreview,paintNativePreview:ports.paintNativePreview,
          current:()=>exactAuthorized?.()===true,
          setSession:ports.setArraySession,log,
        });
        return;
      }
      const owner=await exactV2.ensure(()=>exactAuthorized?.()===true&&exactEligible());
      if(owner&&owner===exactV2.active()&&exactAuthorized())exactLine.start(layerCreation);
      return;
    }}
  if(locked||isExactJsonCommandDraft(name+" "+raw)||exactLineArgs){
    const units=rhinoOptionsRef.current.units;
    const standaloneLine=!queuedLine&&!parsed.inMacro&&!ownsAiSession&&isExplicitExactLineV2(name,raw)&&
      prepareExactLineV2(raw,units,"line-intent");
    const owner=standaloneLine?exactV2.active():undefined;
    const base=owner?.controller?.canSave?.()?exactV2.current():undefined;
    const attempt=executeExactAppCommandV2(exactV2,exactEligible,name,raw,units,viewV2,exactPicks.get().body,
      projectNameRef.current,log,exactAuthorized,()=>uid(name==="Line"?"curve":"body"),
      ()=>exactPicks.get().body,()=>exactPicks.get().curve,layerCreation);
    if(base&&owner?.controller.state?.().phase==="pending"){
      // With an existing ready owner, the actual Line route enters native
      // execute synchronously. It alone owns this before-ack pending window.
      const key=lineStartGate.reset,writing={owner,base};
      directLineWrites.set(key,writing);
      try{if(await attempt)return;}
      finally{if(directLineWrites.get(key)===writing)directLineWrites.delete(key);}
    }else if(await attempt)return;
  }
  if (!parsed.hasExplicitArgs || !PRIMITIVE_KINDS[parsed.spec.name]) return executeParsedBody(parsed, undefined, ownsAiSession);
  const edit = { session: documentStore.session, name: parsed.spec.name, cancelled: false };
  pendingExplicitEdits.current.add(edit);
  try { await executeParsedBody(parsed, edit, ownsAiSession); }
  finally { pendingExplicitEdits.current.delete(edit); }

}
