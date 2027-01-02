import {resolveExactSubobjectSelectionV2} from "./exactTransformGestureV2";
import {exactSelectedComponentsV2} from "./exactSubobjectSetV2";
import {useOpeningNativeDisplayPreviewV2} from "./useOpeningNativeDisplayPreviewV2";
import {isNativeSubdCommandV2,openBlankSubdLeaseV2} from "./exactSubdToolV2";
import {createExactControlEditToolV2} from "./exactControlEditToolV2";
import {readNativeControlLatticeV2} from "./kernelControlLatticeV2";
import {layerCreationIdentityV2} from "./exactLayerCreationV2";
import {createExactSelectionRetentionV2} from "./exactSelectionRetentionV2";
import {createCircleHeightPortV2} from "./exactCircleHeightPortV2";
import {startSelectedBooleanV2} from "./selectedUnionV2";
import type {BooleanStageRequestV2} from "./orderedBooleanV2";
import {createExactCurveExtrudePreviewV2} from "./exactCurveExtrudePreviewV2";
import {useExactUnionDraftV2} from "./useExactUnionDraftV2";
import type {M2Ghost,M2SetPtPeekV2} from "./m2ToolPortsV2";
import {isBoundaryMoveV2} from "./wave5SurfaceInputV2";
import {createM2WorkbenchV2} from "./m2WorkbenchV2";
import type {OffsetPairGhostV2,OffsetPairPortV2} from "./orderedExactEditV2";
import type {ExactOutputsPreviewV2,ExactOutputPresentationV2} from "../viewport/exactOutputsPreviewSceneV2";
import {orderedWorkbenchV2} from "./orderedWorkbenchV2";
import {createExactGroupInteractionV2,exactGroupInspectorSummaryV2,exactWholeSelectionEntityIdsV2} from "./exactGroupEditV2";
import type {GumballTransformDelta} from "../types/blueprint";
import {exactSubGripFrameV2} from "./exactSubGripFrameV2";
import { startTransition, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import type { MeasurementUnit } from "../core/measurement";
import type { ExactCurvePickV2 } from "../viewport/kernelReadDisplay";
import { bindKernelViewportV2 } from "./kernelViewportV2";
import { bindExactSubobjectEditV2, nativeSubobjectTargetV2 } from "./exactSubobjectEditV2";
import { armExactSketchPullV2,createExactAppSessionV2 } from "./exactAppSessionV2";
import type { DocumentStore } from "./documentStore";
import type { KernelDisplayPickV2, KernelReadProjectionV2 } from "./kernelReadProjectionV2";
import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { ExactEditEntityV2 } from "./exactEditV2";
import {createExactCornerToolV2} from "./exactCornerToolV2";
import { createExactCurveEditPickToolV2 } from "./exactCurveEditPickToolV2";
import { createExactSurfacePickToolV2, createSweepPresentationGuardV2 } from "./exactSurfacePickToolV2";
import { createExactRevolveToolV2 } from "./exactRevolveToolV2";
import {createExactCurveConstructionV2,isExactCurveConstructionV2} from "./exactCurveConstructionV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {KernelDisplayPlacementV2} from "./kernelReadProjectionV2";
import { createInspectorMassReaderV2 } from "./inspectorMassV2";
import { createWorkbenchFeaturePickerV2 } from "./workbenchFeaturePickerV2";
import { createExactInteractionSelectionV2, type ExactPickGroupV2, type ExactPickModeV2 } from "./exactInteractionSelectionV2";
import {beginExactGumballV2,beginExactSubobjectTransformV2,type ExactSubobjectTransformDraftV2,type ExactGumballCommitV2} from "./exactGumballInteractionV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {preparedProjectionBatchV2} from "../api/kernelProjectPullV2";
import { createExactLineStartGateV2 } from "./exactLineAppToolV2";
import { useExactSolidPreviewV2 } from "./useExactSolidPreviewV2";
import { useExactArrayDraftV2 } from "./useExactArrayDraftV2";
import {prepareExactSolidFeatureV2,exactEdgeBatchV2} from "./exactSolidFeatureV2";
import {createExactSingleComponentToolV2} from "./exactSingleComponentToolV2";
import {createExactEdgeFeatureToolV2} from "./exactEdgeFeatureToolV2";
import {createExactSolidBatchToolV2,solidFeatureHitKeyV2,type ExactSolidFeatureHitV2} from "./exactSolidBatchToolV2";
import {prepareExactSolidBatchFeatureV2} from "./exactSolidBatchFeatureV2";
import {createExactFaceCommandToolV2} from "./exactFaceCommandToolV2";
import {createExactPipeCommandToolV2} from "./exactPipeCommandToolV2";
import { uid } from "./sceneHelpers";
import { subscribeViewportInteractionTransition, viewportInteractionGeneration } from "../rhino/interactionPreference";
import {captureExactPreviewAuthorityV2} from "./exactPreviewAuthorityV2";

type Store = Pick<DocumentStore<unknown>,
  "session" | "subscribe" | "getKernelReadProjectionV2" | "bindKernelReadProjectionV2">;
type Live<T> = { readonly current: T };
type Report = (kind: "info" | "error" | "result", message: string) => void;
type Ports = {
  documentStore: Store;
  isTauri: boolean;
  log: Report;
  rhinoOptionsRef: Live<{units: MeasurementUnit; appearance: {language: string};modelingAids?:{pushPullMode?:string}}>;
  hiddenMeshIdsRef: Live<readonly string[]>;
  lockedMeshIdsRef: Live<readonly string[]>;
  deletedMeshIdsRef: Live<readonly string[]>;
  hiddenCurveIdsRef: Live<readonly string[]>;
  lockedCurveIdsRef: Live<readonly string[]>;
  clearLegacySelection(): void;
  blueprintFocusRef: {current:boolean};
  cplaneRef: Readonly<{version:number}>;
  readPointSession():InteractiveSessionState|null;
  setPointSession(next:InteractiveSessionState|null):void;
  exactBlockFromView?:Live<((hit:import("./exactBlockToolV2").ExactBlockOccurrencePickV2)=>boolean)|undefined>;
};

type MarqueeBinding = Partial<Pick<ReturnType<typeof bindKernelViewportV2>,"ownsPoint">> & Pick<ReturnType<typeof bindKernelViewportV2>, "view" | "ownsCurve"> &
  Pick<ReturnType<typeof bindExactSubobjectEditV2>, "owns">;

/** The current projection is compared by identity. A replacement project can
 * legitimately reuse both the previous document id and revision. */
export function acceptWorkbenchMarqueeV2(binding: MarqueeBinding | undefined,
  lease: ExactAuthoringLeaseV2 | undefined, published: KernelReadProjectionV2 | undefined,
  selection: ReturnType<typeof createExactInteractionSelectionV2>,
  hits: ExactPickGroupV2, mode: ExactPickModeV2) {
  if (!binding || !lease || binding.view !== published || published?.documentId !== lease.documentId ||
      published.revision !== lease.revision || published.documentGraph?.status === "unavailable") return false;
  if (mode !== "replace" && !hits.bodies.length && !hits.curves.length && !hits.points?.length && !hits.drawingOccurrences?.length) return false;
  const bodies = hits.bodies.filter(binding.owns), curves = hits.curves.filter(binding.ownsCurve);
  const points=hits.points?.filter(p=>binding.ownsPoint?.(p));
  const graph=published.documentGraph;
  const rootIds=new Set(graph?.status==="ready"?graph.instances.filter(i=>i.owner.kind==="model"&&i.mode!=="hidden").map(i=>i.id):[]);
  const drawingOccurrences=hits.drawingOccurrences?.filter(id=>rootIds.has(id));
  const occurrenceProof=hits.drawingOccurrenceProof;
  // The renderer's clipped-root receipt must survive the actual workbench
  // callback unchanged. A stale or filtered authorized set cannot be applied
  // as a partial group, and naked IDs never gain a receipt here.
  if(occurrenceProof&&(!occurrenceProof()||drawingOccurrences?.length!==hits.drawingOccurrences?.length||
      bodies.length!==hits.bodies.length||curves.length!==hits.curves.length||(points?.length??0)!==(hits.points?.length??0)))return false;
  selection.marquee(binding.view, {bodies, curves,...(points?.length?{points}:{}),
    ...(drawingOccurrences?.length?{drawingOccurrences,...(occurrenceProof?{drawingOccurrenceProof:occurrenceProof}:{})}:{})}, mode);
  return bodies.length + curves.length + (points?.length??0) + (drawingOccurrences?.length??0) > 0;
}

/** Native replacement owns confirmation while its draft is active. Its own
 * enter gate still requires a current, painted lease and handles repeated input. */
export async function finishExactWorkbenchToolsV2(
  replacement:{active():boolean;enter():boolean},
  ordered:{active():boolean;finish():boolean|Promise<boolean>},
  corner:{finish():boolean},
  curve:{finish():boolean|Promise<boolean>},
):Promise<boolean>{
  if(replacement.active())return replacement.enter();
  if(ordered.active())return ordered.finish();
  return corner.finish()||await curve.finish();
}

/** Bridges an ordered tool to the detached-output painter. clear() retires
 * this incarnation's presentation, never a newer port's or an Array's. The
 * native controller still owns mark/commit/cancel and checks current again. */
export function createWorkbenchOffsetPairPortV2(
  bind:(lease:ExactAuthoringLeaseV2)=>{current():boolean;prepare:OffsetPairPortV2["peek"]}|undefined,
  present:(view:ExactOutputsPreviewV2)=>void, retire:(view:ExactOutputsPreviewV2)=>void,
  report:Report,
){
  type Grant={current():boolean;ghost?:OffsetPairGhostV2;view?:ExactOutputsPreviewV2};
  let grant:Grant|undefined;
  const clear=()=>{const old=grant;grant=undefined;if(old?.view)retire(old.view);};
  const port:OffsetPairPortV2={clear,capture:lease=>bind(lease)?.current??(()=>false),async peek(lease,cmd,current){
    clear();
    const binding=bind(lease);
    if(!binding||!binding.current()||!current())return;
    const g:Grant={current:()=>grant===g&&binding.current()&&current()};
    grant=g;
    try{
      const result=await binding.prepare(lease,cmd,g.current);
      if(!result)return;
      if(!g.current()){
        if((await result.cancel()).kind!=="unchanged")report("error","Offset: stale native preview cancellation not confirmed.");
        return;
      }
      return g.ghost=result;
    }finally{if(grant===g&&!g.ghost)clear();}
  },show(ghost,drawn){
    const g=grant;
    if(!g||g.ghost!==ghost||!g.current())throw Error("Offset preview authority expired");
    const overlay:ExactOutputsPreviewV2={lease:ghost.lease,projection:ghost.projection,rendered(ids,projection){
      if(g.view===overlay&&g.current()&&projection===ghost.projection)drawn(ids,projection);
    }};
    g.view=overlay;present(overlay);
  }};
  return {port,stale:()=>!!grant&&!grant.current()};
}

/** A body review and an offset pair cannot both certify a draw in one frame.
 * Keep external Array presentation unchanged and revoke BOTH on overlap. */
export function detachedOwnershipV2<T>(array:T|undefined,other:boolean,pair:T|undefined,surface:T|undefined){
  const external=!!array||other;
  return {blockPair:external||!!surface,blockSurface:external||!!pair,
    visible:array??(external||pair&&surface?undefined:pair??surface)};
}

/** This hook owns the exact document, its displayed projection, current proven
 * picks and edit tool lifetimes. None of the UI's cached geometry is writable. */
export function useExactWorkbenchV2({documentStore, isTauri, log, rhinoOptionsRef, hiddenMeshIdsRef,
  lockedMeshIdsRef, deletedMeshIdsRef,hiddenCurveIdsRef,lockedCurveIdsRef, clearLegacySelection, blueprintFocusRef,cplaneRef,readPointSession,setPointSession,exactBlockFromView}: Ports) {
  const kernelDocumentSession = documentStore.session;
  const opening=useOpeningNativeDisplayPreviewV2(rhinoOptionsRef.current.appearance.language);
  const exactV2 = useMemo(() => createExactAppSessionV2(documentStore,isTauri,undefined,undefined,opening.presenter), [documentStore,isTauri,opening.presenter]);
  const readV2=useSyncExternalStore(documentStore.subscribe,documentStore.getKernelReadProjectionV2);
  const bodyBindingV2=useMemo(()=>readV2?bindKernelViewportV2(readV2,exactV2.current):undefined,[readV2,exactV2]);
  const lineStartGate=useMemo(createExactLineStartGateV2,[]);
  // Point capture can complete before Rust is ready. Keep command ownership
  // alive through pointer-up, but invalidate it on cancellation or replacement.
  const primitiveGate=useMemo(createExactLineStartGateV2,[]);
  const exactPicks = useMemo(createExactInteractionSelectionV2, []);
  const selectionRetention=useMemo(()=>createExactSelectionRetentionV2(exactPicks,documentStore.getKernelReadProjectionV2),[exactPicks,documentStore]);
  useEffect(()=>exactV2.subscribeCommitted(selectionRetention.accept),[exactV2,selectionRetention]);
  const arrayPreview=useExactArrayDraftV2(log),unionPreview=useExactUnionDraftV2(log);
  useEffect(()=>exactPicks.subscribe(unionPreview.tool.invalidate),[exactPicks,unionPreview.tool]);
  useEffect(()=>{unionPreview.tool.invalidate();},[unionPreview.tool,cplaneRef.version,readV2,kernelDocumentSession]);
  const [surfacePreview,setSurfacePreview]=useState<ExactOutputPresentationV2>();
  const sweepPresentation=useMemo(createSweepPresentationGuardV2,[]);
  const orderedFlight=useRef<()=>Promise<void>>();
  useEffect(()=>exactPicks.subscribe(arrayPreview.tool.invalidate),[exactPicks,arrayPreview.tool]);
  useEffect(()=>subscribeViewportInteractionTransition(arrayPreview.tool.invalidate),[arrayPreview.tool]);
  useEffect(()=>{arrayPreview.tool.invalidate();},[arrayPreview.tool,cplaneRef.version,readV2,kernelDocumentSession]);
  const exactGroup=useMemo(createExactGroupInteractionV2,[]);
  const priorGroupSeed=useRef<{view:typeof readV2;body?:KernelDisplayPickV2;curve?:ExactCurvePickV2}>();
  useSyncExternalStore(exactGroup.subscribe,()=>exactGroup.current(readV2)??"");
  const exactGroupEdit=exactGroup.state(readV2);
  const groupSnapshot=useSyncExternalStore(exactPicks.subscribe,()=>readV2?.documentGraph?.status==="ready"&&readV2.documentGraph.groups.length
    ?exactPicks.get():undefined);
  const exactDrawingOccurrencesV2=useSyncExternalStore(exactPicks.subscribe,()=>exactPicks.get().drawingOccurrences);
  const selectedExactGroup=groupSnapshot&&exactGroupInspectorSummaryV2(readV2,exactWholeSelectionEntityIdsV2(groupSnapshot,readV2),exactGroupEdit?.groupId);
  const exitExactGroup=useCallback(()=>{
    if(!exactGroup.exit())return false;
    exactPicks.clear();log("info","Exited exact Group edit.");return true;
  },[exactGroup,exactPicks,log]);
  const surfaceLive=useRef({bodyBindingV2,readPointSession,setPointSession});
  surfaceLive.current={bodyBindingV2,readPointSession,setPointSession};
  const exactSurface = useMemo(() => {
    const ports={
      current:exactV2.current,
      prepare:(lease:ExactAuthoringLeaseV2,feature:import("./exactSurfacePickToolV2").ExactSurfaceFeatureV2)=>
        exactV2.active()?.controller.prepareSurfaceFeature(lease,feature) ?? Promise.resolve({kind:"rejected",code:"ownerUnavailable"} as const),
      execute:(lease:ExactAuthoringLeaseV2,command:Readonly<Record<string,unknown>>)=>
        exactV2.active()?.controller.execute(lease,command) ?? Promise.resolve({kind:"rejected",code:"ownerUnavailable"} as const),
      mintId:()=>uid("feature"),report:log,
      selectedCurves:()=>{
        const sel=exactPicks.get();
        if(sel.group?.curves.length)return sel.group.curves;
        return sel.curve?[sel.curve]:[];
      },
    };

    const resolve=(hit:ExactCurvePickV2)=>{
      const binding=surfaceLive.current.bodyBindingV2;
      if(!binding||binding.view!==documentStore.getKernelReadProjectionV2()||!binding.ownsCurve(hit))return;
      return binding.view.curveCaches?.find(c=>c.entityId===hit.entityId);
    };
    const selected=()=>exactPicks.get().curve;
    const session=()=>surfaceLive.current.readPointSession();
    const setSession=(next:InteractiveSessionState|null)=>surfaceLive.current.setPointSession(next);
    const circleHeight=createCircleHeightPortV2(r=>{
      const owner=exactV2.active(),view=documentStore.getKernelReadProjectionV2(),pin=sweepPresentation.pin();
      const plane=cplaneRef.version,sel=exactPicks.version,generation=viewportInteractionGeneration();
      if(!owner||!view)return;
      return {controller:owner.controller,published:view,
        resolve:(hit:ExactCurvePickV2)=>hiddenCurveIdsRef.current.includes(hit.entityId)||lockedCurveIdsRef.current.includes(hit.entityId)||lockedMeshIdsRef.current.includes(hit.entityId)||hiddenMeshIdsRef.current.includes(hit.entityId)||
          deletedMeshIdsRef.current.includes(hit.entityId)?undefined:resolve(hit),
        stillCurrent:()=>owner===exactV2.active()&&documentStore.getKernelReadProjectionV2()===view&&pin()&&
          plane===cplaneRef.version&&sel===exactPicks.version&&generation===viewportInteractionGeneration()&&!unionPreview.tool.active()};
    },()=>uid("circle-extrude"),setSurfacePreview,old=>setSurfacePreview(view=>view===old?undefined:view),log);
    const sweep=createExactSurfacePickToolV2({...ports,loftReview:{
      owner:()=>exactV2.active(),session,setSession,
      async releasedOrdered(){
        const owner=exactV2.active(),settled=orderedFlight.current;if(!owner||!settled)return false;
        await settled();
        return owner===exactV2.active()&&settled===orderedFlight.current&&owner.controller.canSave();
      },
      pinSweep:freezeSelection=>{
        const plane=cplaneRef.version,generation=viewportInteractionGeneration(),sel=exactPicks.version,owner=exactV2.active();
        const viewFree=sweepPresentation.pin();
        return ()=>viewFree()&&!unionPreview.tool.active()&&!!owner&&owner===exactV2.active()&&plane===cplaneRef.version&&generation===viewportInteractionGeneration()&&(!freezeSelection||sel===exactPicks.version);
      },
      async sweepDraft(lease,id,command,current,signal,creation){
        const controller=exactV2.active()?.controller;if(!controller||!current())return {error:"stale sweep owner"};
        if(creation?.authored){
          const wrapped=creation.wrap(command,lease);
          if(wrapped.kind!=="ready")return {error:wrapped.reason};
          const edit=wrapped.command,identity=layerCreationIdentityV2(edit);
          if(!identity||identity.entityId!==id||identity.kind!==command.type)return {error:"invalid layer output identity"};
          const peek=await controller.peekLayerBody(lease,edit);
          if(peek.kind!=="projection")return {error:peek.kind==="rejected"?peek.message??peek.code:peek.kind};
          const projected=peek.projection,cache=projected.caches[0];
          if(signal.aborted||!current()||!creation.current()||projected.documentId!==lease.documentId||projected.revision!==lease.revision||
             projected.documentGraph||projected.unavailable.length||projected.curveCaches?.length||projected.pointCaches?.length||
             projected.caches.length!==1||cache.bodyId!==id)return {error:"expired native layer sweep"};
          let painted=false,retired=false;
          const view:ExactOutputPresentationV2={layerRead:{...lease,outputs:[{id,kind:"body"}]},projection:projected,rendered(ids,pr){
            if(!retired&&current()&&creation.current()&&pr===projected&&ids.length===1&&ids[0]===id)painted=true;
          }};
          const clear=()=>{retired=true;setSurfacePreview(old=>old===view?undefined:old);};
          setSurfacePreview(view);
          return {painted:()=>painted&&!retired,cancel:async()=>{clear();},async commit(){
            if(retired||!painted||!current()||!creation.current())return false;
            clear();return (await controller.execute(lease,edit)).kind==="published";
          }};
        }
        const p=await controller.previewOutputs(lease,uid("sweep-preview"),[{kind:"body",id}],command,current,signal);
        if(p.kind!=="preview")return {error:p.kind==="rejected"?p.message??p.code:p.kind};
        let painted=false,retired=false;
        const view:ExactOutputsPreviewV2={lease:p.lease,projection:p.projection,rendered(ids,projection){
          // Called by the existing output overlay only after real onscreen draws.
          if(!retired&&current()&&controller.markPreviewOutputsRendered(lease,p.lease,ids,projection))painted=true;
        }};
        const clear=()=>setSurfacePreview(old=>old===view?undefined:old);
        const cancel=async()=>{if(retired)return;retired=true;clear();
          const result=await controller.cancelPreviewOutputs(lease,p.lease);if(result.kind!=="unchanged")log("error","Sweep: could not verify preview cancellation.");};
        if(!current()||signal.aborted){await cancel();return {error:"expired sweep preview"};}
        setSurfacePreview(view);
        return {painted:()=>painted&&!retired, cancel, async commit(){
          if(retired||!painted||!current())return false;
          const r=await controller.commitPreviewOutputs(lease,p.lease);
          if(r.kind!=="published"){await cancel();return false;}
          retired=true;clear();return true;
        }};
      },
      resolve:hit=>hiddenCurveIdsRef.current.includes(hit.entityId)||lockedCurveIdsRef.current.includes(hit.entityId)||lockedMeshIdsRef.current.includes(hit.entityId)||hiddenMeshIdsRef.current.includes(hit.entityId)||
        deletedMeshIdsRef.current.includes(hit.entityId)?undefined:resolve(hit),
    }});
    const revolve=createExactRevolveToolV2({...ports,resolve,selected,session,setSession});
    const extrudePreview=createExactCurveExtrudePreviewV2(()=>{
      const owner=exactV2.active(),view=documentStore.getKernelReadProjectionV2(),pin=sweepPresentation.pin();
      const plane=cplaneRef.version,sel=exactPicks.version,generation=viewportInteractionGeneration();
      if(!owner||!view)return;
      return {controller:owner.controller,current:()=>owner===exactV2.active()&&documentStore.getKernelReadProjectionV2()===view&&pin()&&
        plane===cplaneRef.version&&sel===exactPicks.version&&generation===viewportInteractionGeneration()&&!unionPreview.tool.active()};
    },()=>uid("extrude-preview"),setSurfacePreview,old=>setSurfacePreview(view=>view===old?undefined:view));
    const curve=createExactCurveConstructionV2({
      ...ports,circleHeight,extrudePreview,
      resolve,selected,session,setSession,
    });
    return {
      selectLoft:sweep.selectLoft,invalidate(){sweep.invalidate();circleHeight.invalidate();extrudePreview.invalidate();},
      start(name:string,raw:string,units:MeasurementUnit,frame?:KernelDisplayPlacementV2,creation?:import("./exactLayerCreationV2").ExactLayerCreationV2){
        sweep.cancel(false);curve.cancel(false);revolve.cancel(false);
        if(name==="Revolve"&&!raw.trim()&&frame)return revolve.start(raw,units,frame);
        if(name==="ExtrudeCrvSolid")return frame&&curve.start("ExtrudeCrv",raw,units,frame,true,creation);
        if(isExactCurveConstructionV2(name))return frame&&curve.start(name,raw,units,frame,undefined,creation);
        return sweep.start(name,raw,units,frame,creation);
      },
      async pick(hit:ExactCurvePickV2){return revolve.pick(hit)||curve.pick(hit)||await sweep.pick(hit);},
      active:()=>sweep.active()||revolve.active()||curve.active(),
      finish:async()=>(await sweep.finish())||revolve.finish()||curve.finish(),
      cancel(announce?:boolean){const a=curve.cancel(announce),b=revolve.cancel(announce);return sweep.cancel(announce)||a||b;},
    };
  },[exactV2,log,documentStore,exactPicks,lockedMeshIdsRef,hiddenMeshIdsRef,deletedMeshIdsRef,lockedCurveIdsRef,hiddenCurveIdsRef,cplaneRef,sweepPresentation,unionPreview.tool]);
  useEffect(()=>exactPicks.subscribe(exactSurface.invalidate),[exactPicks,exactSurface]);
  useEffect(()=>subscribeViewportInteractionTransition(exactSurface.invalidate),[exactSurface]);
  useEffect(()=>{exactSurface.invalidate();},[exactSurface,cplaneRef.version,readV2,kernelDocumentSession]);
  const clearExactSelectionV2 = exactPicks.clear;
  const solidCancelRef = useRef<()=>boolean>();
  const subBindingV2 = useMemo(()=>bodyBindingV2 && bindExactSubobjectEditV2(bodyBindingV2,exactV2.current),[bodyBindingV2,exactV2]);
  const inspectExactMass=useMemo(()=>createInspectorMassReaderV2(exactV2,bodyBindingV2),[exactV2,bodyBindingV2]);
  const [typedPickEpoch,bumpTypedPickEpoch]=useState(0);
  const [featureComponentMode,setFeatureComponentMode]=useState<"edge"|"face">();
  const featurePicker=useMemo(()=>createWorkbenchFeaturePickerV2({
    componentMode:kind=>{setFeatureComponentMode(kind);bumpTypedPickEpoch(n=>n+1);},
    selectedComponents(){const snap=exactPicks.get();return snap.view===documentStore.getKernelReadProjectionV2()?
      snap.subObjects??(snap.body?.intent==="subObject"?[...(snap.body.previous?[snap.body.previous]:[]),snap.body.pick]:[]):[];},
    current:()=>exactV2.active()?.controller.canSave()?exactV2.current():undefined,
    owns(pick,intent){return !!subBindingV2?.owns(pick) && bodyBindingV2?.view===documentStore.getKernelReadProjectionV2() &&
      bodyBindingV2?.view.documentGraph?.status!=="unavailable" && !lockedMeshIdsRef.current.includes(pick.bodyId) &&
      !hiddenMeshIdsRef.current.includes(pick.bodyId) && !deletedMeshIdsRef.current.includes(pick.bodyId) &&
      (intent==="body"?!!bodyBindingV2?.bodyEditSelection(pick):!bodyBindingV2?.ownsBody(pick));},
    mintId:()=>uid("exact"),execute:(lease,cmd)=>exactV2.active()?.controller.execute(lease,cmd)??Promise.resolve({kind:"rejected",code:"ownerUnavailable"}),
    report:log,language:()=>rhinoOptionsRef.current.appearance.language==="zh-CN"?"zh-CN":"en",
  }),[bodyBindingV2,subBindingV2,exactV2,exactPicks,documentStore,log,rhinoOptionsRef,lockedMeshIdsRef,hiddenMeshIdsRef,deletedMeshIdsRef]);
  useEffect(()=>()=>{featurePicker.cancel(false);},[featurePicker]);
  const [nativePreview,setNativePreview]=useState<M2Ghost&{trimSources?:readonly string[]}>();
  const [controlTick,bumpControlTick]=useState(0);
  const peekSetPt=useCallback<M2SetPtPeekV2>(async(lease,command,signal)=>{
    const owner=exactV2.active(),r=await owner?.controller.peekM2(lease,command,undefined,signal);
    if(owner!==exactV2.active()||signal.aborted)return {kind:"rejected"};
    if(r?.kind==="unchanged")return {kind:"unchanged"};
    if(r?.kind!=="projection")return {kind:"rejected",...(r?.kind==="rejected"?{message:r.message??r.code}:{})};
    const v=r.projection;
    return {kind:"projection",ghost:{lease,bodies:v.caches,curves:v.curveCaches??[],points:v.pointCaches??[]}};
  },[exactV2]);
  const controlTool=useMemo(()=>createExactControlEditToolV2({
    view:documentStore.getKernelReadProjectionV2,
    targets(){
      const s=exactPicks.get(),v=documentStore.getKernelReadProjectionV2();
      if(!v||s.view!==v||v.documentGraph?.status==="unavailable")return [];
      const unlocked=(id:string)=>!hiddenMeshIdsRef.current.includes(id)&&!lockedMeshIdsRef.current.includes(id)&&!deletedMeshIdsRef.current.includes(id)&&!hiddenCurveIdsRef.current.includes(id)&&!lockedCurveIdsRef.current.includes(id);
      const graph=v.documentGraph,allowed=(id:string)=>{
        if(!unlocked(id))return false;if(graph?.status!=="ready")return true;
        const obj=graph.objects.find(o=>o.entityId===id);if(!obj)return true;
        if(obj.mode!=="normal"||obj.owner.kind!=="model")return false;
        let layer=graph.layers.find(l=>l.id===obj.layer);while(layer){if(layer.locked||!layer.visible)return false;layer=graph.layers.find(l=>l.id===layer!.parent);}return true;
      };
      const components=s.subObjects?.length?s.subObjects:s.body?.intent==="subObject"?[s.body.pick,...(s.body.previous?[s.body.previous]:[])]:[];
      if(components.length)return components.filter(p=>p.kind==="face"&&allowed(p.bodyId)).map(p=>({entity:p.bodyId,face:p.id}));
      const ids=[...(s.body?[s.body.pick.bodyId]:[]),...(s.curve?[s.curve.entityId]:[]),...(s.group?.bodies.map(b=>b.bodyId)??[]),...(s.group?.curves.map(c=>c.entityId)??[])];
      return [...new Set(ids)].filter(allowed).map(entity=>({entity}));
    },
    read:(view,ids,signal)=>readNativeControlLatticeV2(view,[...ids],signal),peekSetPt,
    async peek(lease,command){const owner=exactV2.active(),r=await owner?.controller.peekM2(lease,command);if(owner!==exactV2.active()||r?.kind!=="projection")return;
      const v=r.projection;return {lease,bodies:v.caches,curves:v.curveCaches??[],points:v.pointCaches??[]};},
    async execute(lease,cmd){
      const owner=exactV2.active();if(!owner)return {kind:"rejected",code:"ownerUnavailable"};
      const retire=selectionRetention.arm(exactPicks.get());const result=await owner.controller.execute(lease,cmd);
      if(result.kind!=="published")retire();return result;
    },
    paint:setNativePreview,changed:()=>bumpControlTick(n=>n+1),report:log,
    session:()=>surfaceLive.current.readPointSession(),setSession:s=>surfaceLive.current.setPointSession(s),
  }),[documentStore,exactV2,exactPicks,selectionRetention,hiddenMeshIdsRef,lockedMeshIdsRef,deletedMeshIdsRef,hiddenCurveIdsRef,lockedCurveIdsRef,log,peekSetPt]);
  useEffect(()=>exactPicks.subscribe(controlTool.refresh),[exactPicks,controlTool]);
  useEffect(()=>{controlTool.refresh();},[controlTool,readV2,kernelDocumentSession]);
  useEffect(()=>subscribeViewportInteractionTransition(()=>controlTool.cancel(false)),[controlTool]);
  const [curveEditPicking,setCurveEditPicking]=useState(false);
  const exactCurveEdit = useMemo(() => createExactCurveEditPickToolV2({
    selected:()=>{const s=exactPicks.get();return s.group?(s.group.bodies.length||s.group.points?.length?[]:s.group.curves):s.curve?[s.curve]:[];},
    authority() {
      const lease = exactV2.current(), view = documentStore.getKernelReadProjectionV2();
      if (!lease || !view || view.documentId !== lease.documentId || view.revision !== lease.revision) return;
      const entities = new Map<string, ExactEditEntityV2>();
      for (const row of view.caches)
        entities.set(row.bodyId, {kind:"body", faceIds:new Set(row.triangleFaceIds)});
      for (const row of view.curveCaches ?? []) entities.set(row.entityId, {kind:"curve"});
      for (const row of view.unavailable) if (!entities.has(row.entityId))
        entities.set(row.entityId, row.kind === "curve" ? {kind:"curve"} : {kind:"body", faceIds:new Set()});
      return {...lease, entities};
    },
    mintId: () => uid("curve"),
    execute: (lease, command) => exactV2.active()?.controller.execute(lease, command)
      ?? Promise.resolve({kind:"rejected", code:"ownerUnavailable"}),
    async peek(lease,command){
      const owner=exactV2.active(),r=await owner?.controller.peekM2(lease,command);
      if(owner!==exactV2.active()||r?.kind!=="projection")return;
      const curves=r.projection.curveCaches??[];
      return {lease,bodies:[],curves,points:[]};
    },
    paint:setNativePreview,setPicking:setCurveEditPicking,
    report: log,
  }), [documentStore, exactV2, exactPicks, log]);
  const [boxPreview,paintBoxPreview]=useState<M2Ghost>();
  const [subTransformPreview,paintSubTransformPreview]=useState<M2Ghost>();
  const subTransformDraft=useRef<ExactSubobjectTransformDraftV2>();
  useEffect(()=>()=>subTransformDraft.current?.cancel(),[]);
  useEffect(()=>{if(subTransformDraft.current&&!subTransformDraft.current.current())subTransformDraft.current.cancel();});
  useEffect(()=>exactPicks.subscribe(()=>subTransformDraft.current?.cancel()),[exactPicks]);

  const [orderedPicking,setOrderedPicking]=useState(false);
  const [cornerPicking,setCornerPicking]=useState(false);
  const [orderedComponentPicking,setOrderedComponentPicking]=useState<"edge"|"face">();
  const [edgeMode,setEdgeMode]=useState<"edge"|"adjust">();
  const edgeBindings=useRef({bodyBindingV2,subBindingV2});edgeBindings.current={bodyBindingV2,subBindingV2};
  const edgeTool=useMemo(()=>{
    const blocked=(id:string)=>lockedMeshIdsRef.current.includes(id)||hiddenMeshIdsRef.current.includes(id)||deletedMeshIdsRef.current.includes(id);
    const owns=(pick:KernelDisplayPickV2)=>{
      const {bodyBindingV2:b,subBindingV2:s}=edgeBindings.current;
      return !!b&&b.view===documentStore.getKernelReadProjectionV2()&&b.view.documentGraph?.status!=="unavailable"&&
        !!s?.owns(pick)&&!b.ownsBody(pick)&&!blocked(pick.bodyId);
    };
    const selected=()=>{
      const snapshot=exactPicks.get();
      if(snapshot.view!==documentStore.getKernelReadProjectionV2())return [];
      return snapshot.subObjects??(snapshot.body?.intent==="subObject"?
        [...(snapshot.body.previous?[snapshot.body.previous]:[]),snapshot.body.pick]:[]);
    };
    return createExactEdgeFeatureToolV2({
      current:exactV2.current,selected,owns,mode:phase=>{setEdgeMode(phase);bumpTypedPickEpoch(n=>n+1);},report:log,
      publish(picks){
        const view=documentStore.getKernelReadProjectionV2();
        if(!view||!picks.every(owns))return false;
        clearLegacySelection();blueprintFocusRef.current=false;exactPicks.components(view,picks,"replace");return true;
      },
      prepare(name,value,picks){
        const view=documentStore.getKernelReadProjectionV2(),lease=exactV2.current();
        if(!view||!lease||!picks.every(owns))return;
        const targets=picks.map(p=>({kind:"edge" as const,bodyId:p.bodyId,edgeId:p.id}));
        const entities=new Map(view.caches.map(c=>[c.bodyId,{kind:"body" as const,faceIds:new Set(c.triangleFaceIds),edgeIds:new Set(c.edgeSegmentIds)}]));
        const prepared=prepareExactSolidFeatureV2(name,value+"m","m",{...lease,targets},{...lease,entities},()=>uid("topology"));
        return prepared.kind==="ready"?exactEdgeBatchV2(prepared.command):undefined;
      },
      stage(name,command,picks,allowed,done){
        const owner=exactV2.active(),lease=exactV2.current(),view=documentStore.getKernelReadProjectionV2(),snap=exactPicks.get();
        if(!owner||!lease||!view||view!==snap.view||!allowed()||!picks.every(owns))return false;
        const held=selected();
        if(held.length!==picks.length||picks.some((pick,i)=>pick!==held[i]))return false;
        const operands=[...new Set(picks.map(p=>p.bodyId))],sv=exactPicks.version,pv=cplaneRef.version,epoch=viewportInteractionGeneration();
        // Authority was minted before masking source residents. The renderer
        // separately proves its masks/paint; don't re-pick hidden source edges.
        const current=()=>allowed()&&owner===exactV2.active()&&view===documentStore.getKernelReadProjectionV2()&&
          lease.documentId===exactV2.current()?.documentId&&lease.revision===exactV2.current()?.revision&&
          exactPicks.version===sv&&cplaneRef.version===pv&&viewportInteractionGeneration()===epoch&&operands.every(id=>!blocked(id));
        unionPreview.tool.stage({name,command,source:view,operands,lease,current,controller:owner.controller,published(){
          if(exactPicks.get()===snap)exactPicks.clear();done();
        }});
        return true;
      },
      cancelPreview(){unionPreview.tool.cancel();},
    });
  },[exactV2,exactPicks,documentStore,cplaneRef,log,unionPreview.tool,lockedMeshIdsRef,hiddenMeshIdsRef,deletedMeshIdsRef,clearLegacySelection,blueprintFocusRef]);
  useEffect(()=>{edgeTool.invalidate();},[edgeTool,readV2,cplaneRef.version,kernelDocumentSession]);

  const [solidBatchMode,setSolidBatchMode]=useState<"body"|"face"|"adjust">();
  const solidBatchTool=useMemo(()=>{
    const blocked=(id:string)=>lockedMeshIdsRef.current.includes(id)||hiddenMeshIdsRef.current.includes(id)||deletedMeshIdsRef.current.includes(id);
    const owns=({pick,intent}:ExactSolidFeatureHitV2)=>{
      const {bodyBindingV2:b,subBindingV2:s}=edgeBindings.current;
      return !!b&&b.view===documentStore.getKernelReadProjectionV2()&&b.view.documentGraph?.status!=="unavailable"&&!blocked(pick.bodyId)&&
        (intent==="body"?!!b.bodyEditSelection(pick):!!s?.owns(pick)&&!b.ownsBody(pick));
    };
    const selected=():ExactSolidFeatureHitV2[]=>{
      const snapshot=exactPicks.get();if(snapshot.view!==documentStore.getKernelReadProjectionV2())return [];
      return [...(snapshot.group?.bodies??(snapshot.body?.intent==="body"?[snapshot.body.pick]:[])).map(pick=>({intent:"body" as const,pick})),
        ...(snapshot.subObjects??(snapshot.body?.intent==="subObject"?[...(snapshot.body.previous?[snapshot.body.previous]:[]),snapshot.body.pick]:[])).map(pick=>({intent:"subObject" as const,pick}))];
    };
    return createExactSolidBatchToolV2({
      current:exactV2.current,selected,owns,mode:setSolidBatchMode,report:log,
      publish(hits){
        const view=documentStore.getKernelReadProjectionV2();if(!view||!hits.every(owns))return false;
        clearLegacySelection();blueprintFocusRef.current=false;
        exactPicks.solidFeature(view,hits.filter(h=>h.intent==="body").map(h=>h.pick),hits.filter(h=>h.intent==="subObject").map(h=>h.pick));return true;
      },
      prepare(name,input,hits){
        const view=documentStore.getKernelReadProjectionV2(),lease=exactV2.current();
        if(!view||!lease||!hits.every(owns))return;
        const targets:import("./exactSolidFeatureV2").ExactSolidFeatureTargetV2[]=hits.map(({pick,intent})=>intent==="body"?{kind:"body",bodyId:pick.bodyId}:
          pick.kind==="edge"?{kind:"edge",bodyId:pick.bodyId,edgeId:pick.id}:{kind:"face",bodyId:pick.bodyId,faceId:pick.id});
        const entities=new Map(view.caches.map(c=>[c.bodyId,{kind:"body" as const,faceIds:new Set(c.triangleFaceIds),edgeIds:new Set(c.edgeSegmentIds)}]));
        return prepareExactSolidBatchFeatureV2(name,input,{...lease,targets},{...lease,entities},()=>uid("topology"));
      },
      stage(name,command,hits,allowed,done){
        const owner=exactV2.active(),lease=exactV2.current(),view=documentStore.getKernelReadProjectionV2(),snap=exactPicks.get();
        if(!owner||!lease||!view||view!==snap.view||!allowed()||!hits.every(owns))return false;
        const held=new Map(selected().map(h=>[solidFeatureHitKeyV2(h),h.pick]));
        if(held.size!==hits.length||hits.some(h=>held.get(solidFeatureHitKeyV2(h))!==h.pick))return false;
        const operands=command.members.map(m=>m.body),sv=exactPicks.version,pv=cplaneRef.version,epoch=viewportInteractionGeneration();
        const current=()=>allowed()&&owner===exactV2.active()&&view===documentStore.getKernelReadProjectionV2()&&
          lease.documentId===exactV2.current()?.documentId&&lease.revision===exactV2.current()?.revision&&
          exactPicks.version===sv&&cplaneRef.version===pv&&viewportInteractionGeneration()===epoch&&operands.every(id=>!blocked(id));
        unionPreview.tool.stage({name,command,source:view,operands,lease,current,controller:owner.controller,published(){
          if(exactPicks.get()===snap)exactPicks.clear();done();
        }});
        return true;
      },
      cancelPreview(){unionPreview.tool.cancel();}
    });
  },[exactV2,exactPicks,documentStore,cplaneRef,log,unionPreview.tool,lockedMeshIdsRef,hiddenMeshIdsRef,deletedMeshIdsRef,clearLegacySelection,blueprintFocusRef]);
  useEffect(()=>{solidBatchTool.invalidate();},[solidBatchTool,readV2,cplaneRef.version,kernelDocumentSession]);

  const pipeTool=useMemo(()=>createExactPipeCommandToolV2({
    current:exactV2.current,
    selectedCurve:()=>exactPicks.get().curve,
    ownsCurve:pick=>!!surfaceLive.current.bodyBindingV2?.ownsCurve(pick),
    wrapLayer(command,lease,railEntityId){
      const graph=documentStore.getKernelReadProjectionV2()?.documentGraph;
      if(graph?.status!=="ready")return command;
      const layer=graph.objects.find(o=>o.entityId===railEntityId)?.layer??graph.layers.find(l=>l.visible&&!l.locked)?.id;
      if(!layer||!lease)return command;
      return {type:"document_edit",edit:{kind:"create_on_layer",edit:{layer,object_id:crypto.randomUUID(),geometry:command}}};
    },
    execute:(lease,command)=>exactV2.active()?.controller.execute(lease,command)??Promise.resolve({kind:"rejected",code:"ownerUnavailable"}),
    mintId:prefix=>uid(prefix),
    report:log,
  }),[exactV2,exactPicks,documentStore,log]);

  const [faceToolMode,setFaceToolMode]=useState<"body"|"face"|"adjust">();
  const faceTool=useMemo(()=>{
    const blocked=(id:string)=>lockedMeshIdsRef.current.includes(id)||hiddenMeshIdsRef.current.includes(id)||deletedMeshIdsRef.current.includes(id);
    const owns=({pick,intent}:ExactSolidFeatureHitV2)=>{
      const {bodyBindingV2:b,subBindingV2:s}=edgeBindings.current;
      return !!b&&b.view===documentStore.getKernelReadProjectionV2()&&b.view.documentGraph?.status!=="unavailable"&&!blocked(pick.bodyId)&&
        (intent==="body"?!!b.bodyEditSelection(pick):!!s?.owns(pick)&&!b.ownsBody(pick));
    };
    const selected=():ExactSolidFeatureHitV2[]=>{
      const snapshot=exactPicks.get();if(snapshot.view!==documentStore.getKernelReadProjectionV2())return [];
      return [...(snapshot.group?.bodies??(snapshot.body?.intent==="body"?[snapshot.body.pick]:[])).map(pick=>({intent:"body" as const,pick})),
        ...(snapshot.subObjects??(snapshot.body?.intent==="subObject"?[...(snapshot.body.previous?[snapshot.body.previous]:[]),snapshot.body.pick]:[])).map(pick=>({intent:"subObject" as const,pick}))];
    };
    return createExactFaceCommandToolV2({
      current:exactV2.current,selected,owns,mode:phase=>{setFaceToolMode(phase);bumpTypedPickEpoch(n=>n+1);},report:log,
      publish(hits){
        const view=documentStore.getKernelReadProjectionV2();if(!view||!hits.every(owns))return false;
        clearLegacySelection();blueprintFocusRef.current=false;
        exactPicks.solidFeature(view,hits.filter(h=>h.intent==="body").map(h=>h.pick),hits.filter(h=>h.intent==="subObject").map(h=>h.pick));return true;
      },
      readCache(bodyId){return documentStore.getKernelReadProjectionV2()?.caches.find(c=>c.bodyId===bodyId);},
      readFaceFrame(bodyId,faceId){
        const view=documentStore.getKernelReadProjectionV2(),cache=view?.caches.find(c=>c.bodyId===bodyId);
        if(!view||!cache)return;
        return exactSubGripFrameV2(cache,{documentId:view.documentId,revision:view.revision,bodyId,kind:"face",id:faceId});
      },
      readLayerFor(bodyId){
        const graph=documentStore.getKernelReadProjectionV2()?.documentGraph;
        if(graph?.status!=="ready")return {authored:false,layer:null};
        const layer=graph.objects.find(o=>o.entityId===bodyId)?.layer??graph.layers.find(l=>l.visible&&!l.locked)?.id??null;
        return {authored:true,layer};
      },
      retainSelection(){return selectionRetention.arm(exactPicks.get());},
      execute(lease,command){return exactV2.active()?.controller.execute(lease,command)??Promise.resolve({kind:"rejected",code:"ownerUnavailable"});},
      mintId:(prefix)=>uid(prefix),
      mintObjectId:()=>crypto.randomUUID(),
    });
  },[exactV2,exactPicks,documentStore,log,selectionRetention,lockedMeshIdsRef,hiddenMeshIdsRef,deletedMeshIdsRef,clearLegacySelection,blueprintFocusRef]);
  useEffect(()=>{faceTool.invalidate();},[faceTool,readV2,cplaneRef.version,kernelDocumentSession]);

  const [singleComponentMode,setSingleComponentMode]=useState<"edge"|"face">();
  const singleComponentTool=useMemo(()=>createExactSingleComponentToolV2({
    current:exactV2.current,mode:kind=>{setSingleComponentMode(kind);bumpTypedPickEpoch(n=>n+1);},notify:log,
    clearSelection(){clearLegacySelection();exactPicks.clear();},
    selected(){const snap=exactPicks.get();return snap.view===documentStore.getKernelReadProjectionV2()?
      snap.subObjects??(snap.body?.intent==="subObject"?[...(snap.body.previous?[snap.body.previous]:[]),snap.body.pick]:[]):[];},
    owns(pick){const {bodyBindingV2:b,subBindingV2:s}=edgeBindings.current;
      return !!b&&b.view===documentStore.getKernelReadProjectionV2()&&!!s?.owns(pick)&&!b.ownsBody(pick)&&
        !lockedMeshIdsRef.current.includes(pick.bodyId)&&!hiddenMeshIdsRef.current.includes(pick.bodyId)&&!deletedMeshIdsRef.current.includes(pick.bodyId);},
    publish(pick){const view=documentStore.getKernelReadProjectionV2();if(!view)return false;
      clearLegacySelection();blueprintFocusRef.current=false;exactPicks.components(view,[pick],"replace");return true;},
    prepare(...args){return edgeBindings.current.subBindingV2?.prepare(...args)??{kind:"rejected",reason:"staleSelection"};},
    execute:(lease,command)=>exactV2.active()?.controller.execute(lease,command)??Promise.resolve({kind:"rejected",code:"ownerUnavailable"}),
    session:()=>surfaceLive.current.readPointSession(),setSession:s=>surfaceLive.current.setPointSession(s),
    retain:()=>selectionRetention.arm(exactPicks.get()),
  }),[exactV2,exactPicks,documentStore,log,selectionRetention,lockedMeshIdsRef,hiddenMeshIdsRef,deletedMeshIdsRef,clearLegacySelection,blueprintFocusRef]);
  useEffect(()=>{singleComponentTool.invalidate();},[singleComponentTool,readV2,cplaneRef.version,kernelDocumentSession]);
  const stageBoolean=useCallback(({name,command,allow}:BooleanStageRequestV2)=>startSelectedBooleanV2(name,command,allow,{
    selection:exactPicks,owner:exactV2.active,current:exactV2.current,published:documentStore.getKernelReadProjectionV2,
    binding:()=>surfaceLive.current.bodyBindingV2,planeVersion:()=>cplaneRef.version,stage:unionPreview.tool.stage,report:log,
    blocked:id=>hiddenMeshIdsRef.current.includes(id)||lockedMeshIdsRef.current.includes(id)||deletedMeshIdsRef.current.includes(id),
  }),[exactPicks,exactV2,documentStore,cplaneRef,unionPreview.tool,log,hiddenMeshIdsRef,lockedMeshIdsRef,deletedMeshIdsRef]);
  const [pairView,setPairView]=useState<ExactOutputsPreviewV2>();
  const competingPairView=useRef(false);
  const pair=useMemo(()=>createWorkbenchOffsetPairPortV2(lease=>{
    const owner=exactV2.active(),published=documentStore.getKernelReadProjectionV2();
    if(!owner||!published||published.documentId!==lease.documentId||published.revision!==lease.revision)return;
    const authority=captureExactPreviewAuthorityV2(()=>({selectionVersion:exactPicks.version,planeVersion:cplaneRef.version}));
    return {current:()=>authority()&&owner===exactV2.active()&&published===documentStore.getKernelReadProjectionV2()&&
      !unionPreview.tool.active()&&!competingPairView.current,
      async prepare(l,cmd,current){const r=await owner.controller.prepareOffsetPair(l,cmd,current);return r.kind==="pair"?r:undefined;}};
  },view=>{sweepPresentation.presentPair(view);setPairView(view);},
  old=>{sweepPresentation.retirePair(old);setPairView(view=>view===old?undefined:view);},log),
    [exactV2,documentStore,exactPicks,cplaneRef,unionPreview.tool,sweepPresentation,log]);
  const ordered=useMemo(()=>orderedWorkbenchV2({
    pairPreview:pair.port,
    splitPreview:{observeFrame:true,paint:setNativePreview,async peek(lease,cmd,kinds){
      const owner=exactV2.active(),r=await owner?.controller.peekM2(lease,cmd,kinds);if(owner!==exactV2.active()||r?.kind!=="projection")return;
      const v=r.projection;return {lease,bodies:v.caches,curves:v.curveCaches??[],points:v.pointCaches??[]};
    }},
    pickedPreview:{observeFrame:true,paint:setNativePreview,async peek(lease,cmd){
      const owner=exactV2.active(),r=await owner?.controller.peekM2(lease,cmd);
      if(owner!==exactV2.active()||r?.kind!=="projection")return;
      const v=r.projection,trimSources=(cmd.edits as readonly {curve:string}[]).map(e=>e.curve);
      return {lease,bodies:[],curves:v.curveCaches??[],points:[],trimSources};
    }},
    makeExtra:(selected,setBooleanSelection,selectedComponents,publishRebuildSelection)=>createM2WorkbenchV2({
      selected,selectedComponents,stageBoolean,setBooleanSelection,current:exactV2.current,clear:exactPicks.clear,mint:()=>uid("exact"),report:log,peekSetPt,
      openSubdPrimitive:current=>openBlankSubdLeaseV2(exactV2,current),
      session:()=>surfaceLive.current.readPointSession(),setSession:s=>surfaceLive.current.setPointSession(s),
      paint:setNativePreview,execute:(lease,cmd)=>exactV2.active()?.controller.execute(lease,cmd)??Promise.resolve({kind:"rejected",code:"ownerUnavailable"}),
      prepareProjectPull:(lease,feature)=>exactV2.active()?.controller.prepareSurfaceFeature(lease,feature)??Promise.resolve({kind:"rejected",code:"ownerUnavailable"}),
      async peek(lease,cmd,refused){const owner=exactV2.active(),r=await (cmd.type==="document_edit"&&!preparedProjectionBatchV2(cmd)?owner?.controller.peekLayerBody(lease,cmd):owner?.controller.peekM2(lease,cmd));if(owner!==exactV2.active())return;
        if(r?.kind!=="projection"){if(r?.kind==="rejected")refused?.(r.message??r.code);return;}
        const v=r.projection;return {lease,bodies:v.caches,curves:v.curveCaches??[],points:v.pointCaches??[]};},
    },documentStore.getKernelReadProjectionV2,(on,kind)=>{setOrderedPicking(on);setOrderedComponentPicking(kind);},publishRebuildSelection),
    ownsComponent:pick=>edgeBindings.current.subBindingV2?.owns(pick)===true,
    publishBooleanPicks(view,bodies){
      exactPicks.marquee(view,{bodies,curves:[]},"replace");return true;
    },
    publishRebuildPicks(view,curves){
      exactPicks.marquee(view,{bodies:[],curves},"replace");
    },
    setPicking:setOrderedPicking,current:exactV2.current,selection:exactPicks.get,clear:exactPicks.clear,
    published:documentStore.getKernelReadProjectionV2,binding:()=>surfaceLive.current.bodyBindingV2,
    session:()=>surfaceLive.current.readPointSession(),setSession:s=>surfaceLive.current.setPointSession(s),
    blocked:id=>lockedMeshIdsRef.current.includes(id)||hiddenMeshIdsRef.current.includes(id)||deletedMeshIdsRef.current.includes(id),
    execute:(lease,command)=>exactV2.active()?.controller.execute(lease,command)??Promise.resolve({kind:"rejected",code:"ownerUnavailable"}),
    async peek(lease,command){
      const owner=exactV2.active(),receipt=await owner?.controller.peekOffsetCurve(lease,command);
      const cache=receipt?.kind==="projection"&&owner===exactV2.active()?receipt.projection.curveCaches?.find(c=>c.entityId===command.edits[0].output_prefix+":1"):undefined;
      return cache?{lease,cache}:undefined;
    },
    paint:setNativePreview,observeOffsetFrame:true,paintCap:setNativePreview,mint:()=>uid("exact"),report:log,
  }),[documentStore,exactV2,exactPicks,log,lockedMeshIdsRef,hiddenMeshIdsRef,deletedMeshIdsRef,stageBoolean,pair,peekSetPt]);
  useLayoutEffect(()=>{orderedFlight.current=ordered.settled;return ()=>{orderedFlight.current=undefined;};},[ordered]);
  const cornerTool=useMemo(()=>createExactCornerToolV2({
    current:exactV2.current,
    resolve(pick){
      const binding=surfaceLive.current.bodyBindingV2;
      if(!binding||binding.view!==documentStore.getKernelReadProjectionV2()||!binding.ownsCurve(pick)||
         lockedMeshIdsRef.current.includes(pick.entityId)||hiddenMeshIdsRef.current.includes(pick.entityId)||
         deletedMeshIdsRef.current.includes(pick.entityId))return;
      const cache=binding.view.curveCaches?.find(c=>c.entityId===pick.entityId);
      return cache;
    },
    mintId:()=>uid("curve"),
    execute:(lease,command)=>exactV2.active()?.controller.execute(lease,command)
      ?? Promise.resolve({kind:"rejected",code:"ownerUnavailable"}),
    async peek(lease,command){
      const owner=exactV2.active();
      const receipt=await owner?.controller.peekM2(lease,command);
      if(receipt?.kind==="projection"&&exactV2.active()===owner)return receipt.projection.curveCaches??[];
    },
    paint:setNativePreview,report:log,setPicking:setCornerPicking,
    selected:()=>{const s=exactPicks.get();return s.group?(s.group.bodies.length||s.group.points?.length?[]:s.group.curves):s.curve?[s.curve]:[];},
    session:()=>surfaceLive.current.readPointSession(),
    setSession:s=>surfaceLive.current.setPointSession(s),
  }),[exactV2,exactPicks,documentStore,log,lockedMeshIdsRef,hiddenMeshIdsRef,deletedMeshIdsRef]);
  useEffect(()=>subscribeViewportInteractionTransition(()=>{singleComponentTool.cancel(false);pipeTool.cancel(false);faceTool.cancel(false);solidBatchTool.cancel(false);edgeTool.cancel(false);cornerTool.cancel(false);ordered.cancel(false);exactCurveEdit.cancel(false);unionPreview.tool.cancel(true);}),[singleComponentTool,pipeTool,faceTool,solidBatchTool,edgeTool,cornerTool,ordered,exactCurveEdit,unionPreview.tool]);
  const curveTools=useMemo(()=>({
    start(name:string,raw:string,units:MeasurementUnit,frame:KernelDisplayPlacementV2,authorized?:()=>boolean,creation?:import("./exactLayerCreationV2").ExactLayerCreationV2,readChart?:import("./m2ToolPortsV2").M2ChartReaderV2){
      singleComponentTool.cancel(false);pipeTool.cancel(false);faceTool.cancel(false);solidBatchTool.cancel(false);edgeTool.cancel(false);ordered.cancel(false);cornerTool.cancel(false);exactCurveEdit.cancel(false);
      unionPreview.tool.cancel();
      const nativeSubd=isNativeSubdCommandV2(name,raw);
      return ((isBoundaryMoveV2(name,raw)||nativeSubd)&&ordered.start(name,raw,units,frame,authorized,creation,nativeSubd?readChart:undefined))||singleComponentTool.start(name,raw,units,authorized)||pipeTool.start(name,raw,units)||faceTool.start(name,raw,units,authorized)||solidBatchTool.start(name,raw,units,authorized)||edgeTool.start(name,raw,units,authorized)||ordered.start(name,raw,units,frame,authorized,creation,readChart)||cornerTool.start(name,raw,units,frame)||exactCurveEdit.start(name,raw,units,frame);
    },
    control:controlTool,
    cancel(announce?:boolean){const single=singleComponentTool.cancel(announce),control=controlTool.cancel(announce),pipe=pipeTool.cancel(announce),face=faceTool.cancel(announce),solid=solidBatchTool.cancel(announce),edge=edgeTool.cancel(announce),a=cornerTool.cancel(announce),b=ordered.cancel(announce),c=unionPreview.tool.cancel(announce);return exactCurveEdit.cancel(announce)||single||pipe||face||solid||edge||a||b||c||control;},
    finish:()=>singleComponentTool.active()?Promise.resolve(singleComponentTool.finish()):controlTool.active()?Promise.resolve(controlTool.finish()):unionPreview.tool.active()?Promise.resolve(unionPreview.tool.enter()):pipeTool.active()?Promise.resolve(pipeTool.finish()):faceTool.active()?Promise.resolve(faceTool.finish()):edgeTool.active()?Promise.resolve(edgeTool.finish()):solidBatchTool.active()?Promise.resolve(solidBatchTool.finish()):finishExactWorkbenchToolsV2(unionPreview.tool,ordered,cornerTool,exactCurveEdit),
    retireOrdered:()=>singleComponentTool.cancel(false)||pipeTool.cancel(false)||faceTool.cancel(false)||solidBatchTool.cancel(false)||edgeTool.cancel(false)||unionPreview.tool.cancel()||ordered.cancel(false),
    text:(raw:string)=>singleComponentTool.text(raw)||controlTool.text(raw)||pipeTool.text(raw)||faceTool.text(raw)||solidBatchTool.text(raw)||edgeTool.text(raw)||ordered.text(raw)||cornerTool.text(raw),active:()=>singleComponentTool.active()||controlTool.active()||pipeTool.active()||faceTool.active()||solidBatchTool.active()||edgeTool.active()||unionPreview.tool.active()||ordered.active()||cornerTool.active()||exactCurveEdit.active(),
  }),[singleComponentTool,pipeTool,faceTool,solidBatchTool,edgeTool,cornerTool,exactCurveEdit,ordered,unionPreview.tool,controlTool]);
  const viewV2=useMemo(()=>{
    if (!bodyBindingV2 || !subBindingV2) return;
    const clearLegacy = () => {
      solidCancelRef.current?.();
      clearLegacySelection();
      blueprintFocusRef.current = false;
    };
    const grouped=(hits:ExactPickGroupV2|undefined)=>{
      if(!hits||hits.bodies.length+hits.curves.length+(hits.points?.length??0)<2)return false;
      return acceptWorkbenchMarqueeV2({...bodyBindingV2,...subBindingV2},exactV2.current(),documentStore.getKernelReadProjectionV2(),exactPicks,hits,"replace");
    };
    return {...bodyBindingV2,...subBindingV2,orderedPicking:orderedPicking||cornerPicking||curveEditPicking||!!controlTool.binding()||!!edgeMode||!!solidBatchMode||!!faceToolMode||!!singleComponentMode||!!featureComponentMode,exclusiveComponentPicking:!!singleComponentMode||!!featureComponentMode||faceTool.exclusiveFaces()||!!orderedComponentPicking,componentPicking:singleComponentMode??featureComponentMode??(edgeMode==="edge"?"edge" as const:(solidBatchMode==="face"||faceToolMode==="face")?"face" as const:orderedComponentPicking),nativePreview:nativePreview??boxPreview??subTransformPreview,controls:controlTool.binding(),
      retainSelection:(display:import("../viewport/kernelReadDisplay").KernelReadDisplay,binding:import("../viewport/kernelReadDisplay").KernelViewportV2Binding)=>{
        if(binding.view!==bodyBindingV2.view)return;
        const allowed=(id:string)=>!lockedMeshIdsRef.current.includes(id)&&!hiddenMeshIdsRef.current.includes(id)&&!deletedMeshIdsRef.current.includes(id);
        const curveAllowed=(id:string)=>!lockedCurveIdsRef.current.includes(id)&&!hiddenCurveIdsRef.current.includes(id);
        selectionRetention.apply(binding.view,target=>{
          const hits=display.rebindEditedSelectionV2(binding,target,allowed,curveAllowed,curveAllowed),seed=priorGroupSeed.current;
          if(hits&&seed&&seed.view===target.sourceSnapshot.view){
            const body=hits.bodies.find(p=>p.bodyId===seed.body?.bodyId),curve=hits.curves.find(p=>p.entityId===seed.curve?.entityId);
            priorGroupSeed.current=body||curve?{view:binding.view,body,curve}:undefined;
          }
          return hits;
        });
      },
      groupEdit:{current:exactGroup.current,doubleClick(view:typeof bodyBindingV2.view){
        if(view!==documentStore.getKernelReadProjectionV2())return false;
        const result=exactGroup.doubleClick(view,exactWholeSelectionEntityIdsV2(exactPicks.get(),view));
        if(!result)return false;
        const seed=priorGroupSeed.current;
        if(result.kind==="enter"&&seed?.view===view){
          if(seed.body)exactPicks.body(view,{intent:"body",pick:seed.body});
          else if(seed.curve)exactPicks.curve(view,seed.curve);
        }else exactPicks.clear();
        log("info",result.kind==="enter"?"Editing exact Group · "+result.name:"Exited exact Group edit.");
        return true;
      }},
      blockEdit:{readLease:exactV2.current,picked:(hit:import("./exactBlockToolV2").ExactBlockOccurrencePickV2)=>exactBlockFromView?.current?.(hit)??false},
      curve:{readLease:exactV2.current,hovering:()=>ordered.hoverPicking()||cornerTool.hovering()||exactCurveEdit.hovering(),
        hover:(hit?:import("../viewport/kernelReadDisplay").ExactCurveHitV2)=>{if(ordered.hoverPicking())ordered.hoverPicked(hit);else if(cornerTool.hovering())cornerTool.hover(hit);else exactCurveEdit.hover(hit?.pick);},
        picked:(pick:ExactCurvePickV2,point?:import("../viewport/kernelReadDisplay").ExactCurveHitV2["point"],groupHits?:ExactPickGroupV2)=>{
          if(singleComponentTool.active()||faceTool.active()||solidBatchTool.active()||edgeTool.active()||featurePicker.miss())return;clearLegacy();
          if(pipeTool.pickCurve(pick))return;
          if(ordered.hoverPicking()){ordered.pickCurve(pick,point);return;}
          if(ordered.active()){if(!ordered.managesSelection())exactPicks.marquee(bodyBindingV2.view,groupHits??{bodies:[],curves:[pick]},"add");}
          else exactPicks.curve(bodyBindingV2.view,pick);
          if(groupHits&&ordered.marquee(groupHits,"add")||ordered.pickCurve(pick,point))return;
          if(cornerTool.active()){
            if(point)void cornerTool.pick({pick,point});
            return;
          }
          const snapshot=exactPicks.get();
          void exactSurface.pick(pick).then(async claimed=>{
            if(claimed||await exactCurveEdit.pick(pick)||exactPicks.get()!==snapshot)return;
            if(grouped(groupHits)){priorGroupSeed.current={view:bodyBindingV2.view,curve:pick};log("info","Exact Group selected.");}
            else startTransition(()=>log("info","Exact curve selected."));
          });
      }},
      pickedComponents:(hits:readonly KernelDisplayPickV2[],mode:"add"|"remove"|"replace"="add")=>{
        if(bodyBindingV2.view!==documentStore.getKernelReadProjectionV2() || !hits.length ||
            !hits.every(hit=>subBindingV2.owns(hit)))return;
        if(singleComponentTool.active()){singleComponentTool.pick(hits,mode);return;}
        if(featurePicker.active()){
          exactPicks.components(bodyBindingV2.view,featurePicker.pickComponents(hits,mode),"replace");
          return;
        }
        if(edgeTool.active()){edgeTool.pick(hits.filter(hit=>hit.kind==="edge"),mode);return;}
        if(faceTool.active()){faceTool.pick(hits.filter(hit=>hit.kind==="face").map(pick=>({intent:"subObject",pick})),mode);return;}
        if(solidBatchTool.active()){solidBatchTool.pick(hits.filter(hit=>hit.kind==="face"||(solidBatchTool.wantsEdges?.()&&hit.kind==="edge")).map(pick=>({intent:"subObject",pick})),mode);return;}
        if(ordered.componentPicking()){ordered.pickComponents(hits,mode);return;}
        exactSurface.cancel(false);if(!controlTool.active())curveTools.cancel(false);clearLegacy();
        exactPicks.components(bodyBindingV2.view,hits,mode);
      },
      blocked:()=>{if(singleComponentTool.active()||faceTool.active()||solidBatchTool.active()||edgeTool.active()||ordered.active()||featurePicker.miss())return;clearExactSelectionV2();exactSurface.cancel(false);curveTools.cancel(false);solidCancelRef.current?.();},
      picked:(pick:KernelDisplayPickV2,intent:"body"|"subObject",extend=false,groupHits?:ExactPickGroupV2)=>{
        if(singleComponentTool.active())return;
        if(edgeTool.active()){if(edgeTool.picking()&&intent==="subObject")edgeTool.pick([pick],"add");return;}
        if(faceTool.active()){
          if(faceTool.picking())faceTool.pick((intent==="body"?(groupHits?.bodies??[pick]):[pick]).map(pick=>({intent,pick})),"add");return;
        }
        if(solidBatchTool.active()){
          if(solidBatchTool.picking())solidBatchTool.pick((intent==="body"?(groupHits?.bodies??[pick]):[pick]).map(pick=>({intent,pick})),"add");return;
        }
        if(ordered.active()){if(ordered.componentPicking()){ordered.pickComponents([pick],"add");return;}if(intent==="body"){if(!ordered.managesSelection())exactPicks.marquee(bodyBindingV2.view,groupHits??{bodies:[pick],curves:[]},"add");if(groupHits)ordered.marquee(groupHits,"add");else ordered.pickBody(pick);}return;}
        const snapshot=exactPicks.get(),prior=snapshot.body,feature=featurePicker.active();
        exactSurface.cancel(false);if(!controlTool.active())curveTools.cancel(false);clearLegacy();
        if(!feature&&intent==="subObject"&&extend){
          // Ordinary component pick adds to the complete typed set, across
          // face/edge/vertex and bodies. Feature tools keep their own filters.
          const priorComponents=exactSelectedComponentsV2(snapshot);
          exactPicks.components(bodyBindingV2.view,[...priorComponents,pick],"replace");
        }else exactPicks.body(bodyBindingV2.view,{pick,intent,previous:extend&&prior?.intent===intent?prior.pick:undefined});
        if(featurePicker.pick(pick,intent))return;
        if(grouped(groupHits)){priorGroupSeed.current={view:bodyBindingV2.view,body:pick};log("info","Exact Group selected.");return;}
        startTransition(()=>log("info",intent==="body"?"Exact body selected.":`Exact ${pick.kind} selected.`));
      },
    };
  },[bodyBindingV2,subBindingV2,featurePicker,exactV2,exactSurface,exactCurveEdit,ordered,orderedPicking,cornerPicking,curveEditPicking,orderedComponentPicking,singleComponentMode,singleComponentTool,featureComponentMode,typedPickEpoch,edgeTool,edgeMode,pipeTool,faceTool,faceToolMode,solidBatchTool,solidBatchMode,nativePreview,boxPreview,subTransformPreview,curveTools,cornerTool,exactPicks,exactGroup,exactBlockFromView,selectionRetention,hiddenCurveIdsRef,lockedCurveIdsRef,clearExactSelectionV2,clearLegacySelection,blueprintFocusRef,log,controlTool,controlTick]);
  const onExactMarquee = useCallback((hits:ExactPickGroupV2, mode:ExactPickModeV2) => {
    if(singleComponentTool.active())return;
    if(faceTool.active()){if(faceTool.picking())faceTool.pick(hits.bodies.map(pick=>({intent:"body",pick})),mode);return;}
    if(solidBatchTool.active()){if(solidBatchTool.picking())solidBatchTool.pick(hits.bodies.map(pick=>({intent:"body",pick})),mode);return;}
    if(edgeTool.active())return;
    const loft=exactSurface.selectLoft(hits,mode);
    if(loft){if(loft!=="refused")acceptWorkbenchMarqueeV2(viewV2,exactV2.current(),documentStore.getKernelReadProjectionV2(),exactPicks,hits,loft);return;}
    const ownsSelection=ordered.managesSelection();
    if (ordered.marquee(hits,mode)){
      if(!ownsSelection)acceptWorkbenchMarqueeV2(viewV2, exactV2.current(), documentStore.getKernelReadProjectionV2(), exactPicks, hits, "add");
      return;
    }
    if (acceptWorkbenchMarqueeV2(viewV2, exactV2.current(), documentStore.getKernelReadProjectionV2(), exactPicks, hits, mode))
      blueprintFocusRef.current = false;
  }, [viewV2, ordered,singleComponentTool,faceTool,solidBatchTool,edgeTool,exactSurface,exactPicks, exactV2, documentStore, blueprintFocusRef]);
  const onBeginExactGumballV2=useCallback<ExactGumballCommitV2>(snapshot=>{
    const owner=exactV2.active(),lease=exactV2.current(),view=viewV2?.view;
    const selection=resolveExactBatchSelectionV2(snapshot,viewV2);
    if(!owner||!lease||!view||!selection)return;
    const blocked=(id:string)=>lockedMeshIdsRef.current.includes(id)||hiddenMeshIdsRef.current.includes(id)||
      deletedMeshIdsRef.current.includes(id);
    return beginExactGumballV2(selection,view,()=>exactPicks.get()===snapshot&&
      view===documentStore.getKernelReadProjectionV2()&&exactV2.active()===owner&&
      owner.controller.canSave()&&!!resolveExactBatchSelectionV2(snapshot,viewV2)&&!selection.bodies.some(row=>blocked(row.bodyId)),
      command=>{const retire=selectionRetention.arm(snapshot);void owner.controller.execute(lease,command).then(result=>{
        if(result.kind!=="published")retire();
        if(result.kind!=="published"&&result.kind!=="unchanged")log("error",result.kind==="rejected"?"Gumball: "+(result.message??result.code):"Gumball: exact transaction not confirmed.");
      },()=>{retire();log("error","Gumball: exact transaction not confirmed.");});},reason=>log("error","Gumball: "+reason));
  },[exactPicks,exactV2,documentStore,viewV2,selectionRetention,log,lockedMeshIdsRef,hiddenMeshIdsRef,deletedMeshIdsRef]);
  const readPreviewAuthority=useCallback(()=>({selectionVersion:exactPicks.version,planeVersion:cplaneRef.version}),[exactPicks,cplaneRef]);
  const onBeginExactSketchPullV2=useCallback((pick:KernelDisplayPickV2,viewCurrent:()=>boolean,options?:import("./exactPushPullOptionsV2").ExactPushPullOptionsV2)=>{
    const current=captureExactPreviewAuthorityV2(readPreviewAuthority);
    return armExactSketchPullV2(exactV2,viewV2,pick,()=>current()&&viewCurrent()&&
      viewV2?.view===documentStore.getKernelReadProjectionV2(),uid("pull"),log,undefined,options,()=>selectionRetention.arm());
  },[exactV2,viewV2,readPreviewAuthority,documentStore,log,selectionRetention]);
  const onBeginExactSubGripV2=useCallback((pick:KernelDisplayPickV2,axis:[number,number,number])=>{
    const snapshot=exactPicks.get();
    if(snapshot.body?.intent!=="subObject"||snapshot.body.pick!==pick||!viewV2?.owns(pick)||viewV2.ownsBody(pick))return;
    const current=captureExactPreviewAuthorityV2(readPreviewAuthority);
    const live=()=>current()&&snapshot.view===documentStore.getKernelReadProjectionV2()&&
      !lockedMeshIdsRef.current.includes(pick.bodyId)&&!hiddenMeshIdsRef.current.includes(pick.bodyId)&&!deletedMeshIdsRef.current.includes(pick.bodyId);
    if(pick.kind==="edge"||pick.kind==="vertex"){
      return armExactSketchPullV2(exactV2,viewV2,pick,live,uid("grip"),log,{mode:"sub_move",axis},undefined,()=>selectionRetention.arm(snapshot));
    }
    const cache=viewV2.view.caches.find(c=>c.bodyId===pick.bodyId),frame=cache&&exactSubGripFrameV2(cache,pick);
    const dot=(v:readonly number[])=>v.reduce((sum,c,i)=>sum+c*axis[i],0);
    const faceMode=frame&&dot(frame.normal)>=1-1e-8
      ?(rhinoOptionsRef.current.modelingAids?.pushPullMode==="extrude"?"pull":"offset")
      :"sub_move" as const;
    return armExactSketchPullV2(exactV2,viewV2,pick,live,uid("grip"),log,{mode:faceMode,axis},undefined,()=>selectionRetention.arm(snapshot));
  },[exactPicks,viewV2,documentStore,lockedMeshIdsRef,hiddenMeshIdsRef,deletedMeshIdsRef,rhinoOptionsRef,exactV2,log,readPreviewAuthority,selectionRetention]);
  const onExtractExactSubobjectV2=useCallback((pick:KernelDisplayPickV2,worldDisplacement:[number,number,number])=>{
    const snapshot=exactPicks.get(),owner=exactV2.active(),lease=exactV2.current();
    if(!owner||!lease||!viewV2||snapshot.body?.intent!=="subObject"||snapshot.body.pick!==pick||!viewV2.owns(pick)||viewV2.ownsBody(pick))return;
    const graph=viewV2.view.documentGraph;
    const source=nativeSubobjectTargetV2(pick);
    const [x,y,z]=worldDisplacement;
    const layer=graph?.status==="ready"?(graph.objects.find(o=>o.entityId===pick.bodyId)?.layer??graph.layers.find(l=>l.visible&&!l.locked)?.id):undefined;
    const object_id=layer?crypto.randomUUID():undefined;
    const cmd={type:"extract_subobject",source,output_id:uid(pick.kind==="face"?"sheet":pick.kind==="edge"?"crv":"point"),world_displacement:{x,y,z},...(layer?{layer,object_id}:{})};
    void owner.controller.execute(lease,cmd).then(res=>{
      if(res.kind==="published")log("result",`Extracted ${pick.kind} copy.`);
      else if(res.kind==="rejected")log("error",`Extract ${pick.kind}: ${res.message??res.code}`);
    });
  },[exactPicks,exactV2,viewV2,log]);
  const onBeginExactSubTransformV2=useCallback((requested:readonly KernelDisplayPickV2[])=>{
    const snapshot=exactPicks.get(),owner=exactV2.active(),lease=exactV2.current();
    if(!owner||!lease||!viewV2||!owner.controller.canSave())return;
    const selected=resolveExactSubobjectSelectionV2(snapshot,viewV2),picks=exactSelectedComponentsV2(snapshot);
    if(!selected||picks.length!==requested.length||!picks.every(p=>requested.includes(p)))return;
    const live=()=>exactPicks.get()===snapshot&&exactV2.active()===owner&&
      documentStore.getKernelReadProjectionV2()===viewV2.view&&!readPointSession()&&
      picks.every(p=>viewV2.owns(p)&&!viewV2.ownsBody(p)&&!lockedMeshIdsRef.current.includes(p.bodyId)&&
        !hiddenMeshIdsRef.current.includes(p.bodyId)&&!deletedMeshIdsRef.current.includes(p.bodyId));
    if(!live())return;
    subTransformDraft.current?.cancel();
    const draft=beginExactSubobjectTransformV2(selected,lease,live,{
      async peek(expected,command){
        const result=await owner.controller.peekM2(expected,command);
        if(!live()||result.kind!=="projection")return;
        return {lease:expected,bodies:result.projection.caches,curves:result.projection.curveCaches??[],points:result.projection.pointCaches??[]};
      },
      paint:paintSubTransformPreview,
    },async command=>{
      const retire=selectionRetention.arm(snapshot);
      try{
        const res=await owner.controller.execute(lease,command);
        if(res.kind==="published")log("result",`Transformed ${picks.length} sub-object(s).`);
        else{retire();if(res.kind==="rejected")log("error",`Transform sub-objects: ${res.message??res.code}`);}
      }catch{retire();log("error","Transform sub-objects: could not confirm the edit.");}
    },()=>{if(subTransformDraft.current===draft)subTransformDraft.current=undefined;});
    if(draft)subTransformDraft.current=draft;
    return draft;
  },[exactPicks,exactV2,viewV2,documentStore,readPointSession,lockedMeshIdsRef,hiddenMeshIdsRef,deletedMeshIdsRef,log,selectionRetention]);
  const onTransformExactSubobjectV2=useCallback((pickOrPicks:KernelDisplayPickV2|readonly KernelDisplayPickV2[],delta:GumballTransformDelta)=>{
    onBeginExactSubTransformV2(Array.isArray(pickOrPicks)?pickOrPicks:[pickOrPicks as KernelDisplayPickV2])?.finish(delta);
  },[onBeginExactSubTransformV2]);
  const solidTool=useExactSolidPreviewV2({
    current(){const owner=exactV2.active(),lease=exactV2.current();return owner&&lease&&viewV2&&viewV2.view===documentStore.getKernelReadProjectionV2()
      ?{lease,controller:owner.controller,binding:viewV2,...readPreviewAuthority()}:undefined;},
    resolve(value){const cur=exactPicks.get().body,lease=exactV2.current();if(!cur||cur!==value||!lease||!viewV2?.owns(cur.pick))return;
      const {pick,previous}=cur; const bodyId=pick.bodyId;
      if(cur.intent==="body")return {kind:"body",bodyId,lease};
      if(pick.kind==="edge")return {kind:"edge",id:pick.id,bodyId,lease};
      if(pick.kind!=="face")return;
      if(previous&&(!viewV2.owns(previous)||previous.kind!=="face"||previous.bodyId!==bodyId))return;
      return {kind:"face",ids:previous&&previous.id!==pick.id?[previous.id,pick.id]:[pick.id],bodyId,lease};},
    prepare(name,raw,target){const cache=viewV2?.view.caches.find(c=>c.bodyId===target.bodyId);
      if(!cache)return;
      const {bodyId,lease}=target,targets=target.kind==="face"?target.ids.map(faceId=>({kind:"face" as const,bodyId,faceId})):
        target.kind==="edge"?[{kind:"edge" as const,bodyId,edgeId:target.id}]:[{kind:"body" as const,bodyId}];
      const prepared=prepareExactSolidFeatureV2(name,raw,rhinoOptionsRef.current.units,{...lease,targets},
        {...lease,entities:new Map([[bodyId,{kind:"body",faceIds:new Set(cache.triangleFaceIds),edgeIds:new Set(cache.edgeSegmentIds)}]])},()=>uid("topology"));
      return prepared.kind==="ready"&&!("members" in prepared.command)?prepared.command:undefined;},
  },log); solidCancelRef.current=solidTool.cancel;
  useEffect(()=>{
    solidCancelRef.current?.();
    const snapshot=exactPicks.get();
    if(snapshot.view && snapshot.view!==documentStore.getKernelReadProjectionV2()&&!selectionRetention.waiting(documentStore.getKernelReadProjectionV2()))clearExactSelectionV2();
  },[readV2,kernelDocumentSession,exactPicks,clearExactSelectionV2,documentStore,selectionRetention]);
  useEffect(() => {
    void exactV2.warmup();
    exactV2.dropStale();
    return () => { exactSurface.cancel(false); curveTools.cancel(false); };
  }, [exactV2, exactSurface, curveTools, kernelDocumentSession]);
  // Release only the competing tool's own native token. A transient conflict
  // invalidates the old generation even if the competing view disappears later.
  const arrayShown=!!arrayPreview.view,unionShown=!!unionPreview.view,boxShown=!!boxPreview,
    orderedShown=!!nativePreview||!!subTransformPreview,solidShown=!!solidTool.view||!!solidTool.panel;
  const owners=detachedOwnershipV2<ExactOutputPresentationV2>(arrayPreview.view,unionShown||boxShown||orderedShown||solidShown,pairView,surfacePreview);
  useLayoutEffect(()=>{
    competingPairView.current=owners.blockPair;
    sweepPresentation.update({array:arrayShown,union:unionShown,box:boxShown,
      ordered:orderedShown,solid:solidShown});
    if(pair.stale())ordered.cancel(false);
    ordered.invalidatePicked();
    exactSurface.invalidate();
  }); // includes hidden, locked, changed plane and revoked selections on committed host renders
  useEffect(()=>exactPicks.subscribe(()=>{if(pair.stale())ordered.cancel(false);}),[exactPicks,pair,ordered]);
  const detachedView=owners.visible;
  return {openingPreview:opening.dialog,exactV2, exactSurface, readV2, lineStartGate, primitiveGate, exactPicks, paintBoxPreview,armExactSelectionRetention:selectionRetention.arm,
    clearExactSelectionV2, readLastPublishedIds:exactV2.lastPublishedIds, inspectExactMass, featurePicker, exactCurveEdit:curveTools, viewV2,
    onExactMarquee, onBeginExactGumballV2,onBeginExactSubGripV2,onExtractExactSubobjectV2,onTransformExactSubobjectV2,onBeginExactSubTransformV2,onBeginExactSketchPullV2, selectedExactGroup,exactGroupEdit,exactDrawingOccurrencesV2,exitExactGroup,solidTool, solidCancelRef,
    arrayPreview:{...arrayPreview,view:detachedView},unionPreview};
}
