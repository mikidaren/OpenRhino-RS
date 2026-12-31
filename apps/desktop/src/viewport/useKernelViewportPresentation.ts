import {useEffect,useMemo,useRef,useSyncExternalStore,type MutableRefObject} from "react";
import type {PreviewFrameV2} from "../app/splitResultPreviewV2";
import type {Viewport3DProps} from "../components/Viewport3D";
import type {KernelReadDisplay} from "./kernelReadDisplay";
import type {createQuadFrameGate} from "./quadFrameGate";
import {nativeTomoAiReviewEvidence,sameReviewLease} from "./nativeTomoAiReviewEvidence";
import {buildNativeReviewConflictOverlay} from "./nativeReviewConflictOverlay";
import {stageGhost} from "../app/nativeTomoAiStageProjectionV2";
import {createNativeTomoAiStageDisplayV2} from "./nativeTomoAiStageDisplayV2";
import {applyNativeTomoAiInspectionVisibility,readNativeTomoAiInspection,subscribeNativeTomoAiInspection} from "../app/nativeTomoAiInspectionV2";

type Props=Pick<Viewport3DProps,"sceneVisibility"|"kernelRead"|"kernelViewportV2"|"displayMode"|"exactSelectionV2"|
  "exactMarqueeSelectionV2"|"exactSelectionIntentV2"|"exactSubObjectsV2"|"exactDrawingOccurrencesV2"|"exactEditIsolationV2">;
type NativePreview=NonNullable<Props["kernelViewportV2"]>["nativePreview"];
type Ports=Props & {
  kernelBinding:MutableRefObject<Props["kernelRead"]>;
  exactBinding:MutableRefObject<Props["kernelViewportV2"]>;
  kernelDisplayRef:MutableRefObject<KernelReadDisplay|null>;
  quadFrames:ReturnType<typeof createQuadFrameGate>;
};

/** Geometry synchronization and paint state use independent invalidation lanes. */
export function useKernelViewportPresentation({
  sceneVisibility,kernelRead,kernelViewportV2,displayMode,exactSelectionV2,exactMarqueeSelectionV2,
  exactSelectionIntentV2,exactSubObjectsV2,exactDrawingOccurrencesV2,exactEditIsolationV2,kernelBinding,exactBinding,kernelDisplayRef,quadFrames,
}:Ports) {
  const mountedGhost=useRef<NativePreview>();
  const staged=stageGhost(kernelViewportV2?.nativePreview);
  const review=useRef<ReturnType<typeof createNativeTomoAiStageDisplayV2>>();
  const evidence=useSyncExternalStore(nativeTomoAiReviewEvidence.subscribe,nativeTomoAiReviewEvidence.read,()=>undefined);
  useEffect(()=>{
    const display=kernelDisplayRef.current,view=kernelViewportV2?.view;
    if(!display||!evidence||!sameReviewLease(evidence.lease,view))return;
    const overlay=buildNativeReviewConflictOverlay(evidence.markers);
    display.group.add(overlay.group);quadFrames.invalidate();
    return()=>{overlay.dispose();quadFrames.invalidate();};
  },[evidence,kernelViewportV2?.view,kernelDisplayRef,quadFrames]);
  const inspection=useSyncExternalStore(subscribeNativeTomoAiInspection,readNativeTomoAiInspection,()=>undefined);
  const visible=useMemo(()=>applyNativeTomoAiInspectionVisibility(kernelViewportV2?.view,sceneVisibility,inspection),
    [kernelViewportV2?.view,sceneVisibility,inspection]);
  useEffect(()=>()=>{
    review.current?.dispose();review.current=undefined;
  },[kernelViewportV2?.view,kernelDisplayRef,quadFrames]);
  useEffect(()=>{
    const display=kernelDisplayRef.current,view=kernelViewportV2?.view;
    if(!display||!view||staged?.lease.documentId!==view.documentId||staged.lease.revision!==view.revision){
      review.current?.dispose();review.current=undefined;return;
    }
    review.current??=createNativeTomoAiStageDisplayV2(display.group,quadFrames.invalidate);
    review.current.sync(staged);
  },[kernelViewportV2?.view,staged,kernelDisplayRef,quadFrames]);
  useEffect(() => {
    kernelBinding.current=kernelRead;
    exactBinding.current=kernelViewportV2;
    const display=kernelDisplayRef.current;
    display?.sync(kernelRead?.view,kernelViewportV2?.view,visible);
    if(display&&kernelViewportV2)kernelViewportV2.retainSelection?.(display,kernelViewportV2);
    quadFrames.invalidate();
  }, [visible,kernelRead,kernelViewportV2,quadFrames]);
  useEffect(()=>{kernelDisplayRef.current?.setComponentHoverV2();quadFrames.invalidate();},
    [kernelViewportV2?.componentPicking,kernelViewportV2?.exclusiveComponentPicking,quadFrames]);
  useEffect(()=>{
    const display=kernelDisplayRef.current;display?.setControlGrips(kernelViewportV2?.controls);quadFrames.invalidate();
    return ()=>display?.setControlGrips();
  },[sceneVisibility,kernelViewportV2?.view,kernelViewportV2?.controls,quadFrames]);
  useEffect(()=>{kernelDisplayRef.current?.setMode(displayMode);quadFrames.invalidate();},[displayMode,quadFrames]);
  useEffect(()=>{
    const display=kernelDisplayRef.current;
    const ghost=staged?undefined:kernelViewportV2?.nativePreview,frame:PreviewFrameV2|undefined=ghost;
    mountedGhost.current=ghost;
    display?.setNativeBatchGhost(kernelViewportV2?.view,ghost);
    quadFrames.invalidate();
    let cancelFrame:(()=>void)|undefined;
    const unavailable=frame?.frameUnavailable;
    const visibility=()=>{if(document.hidden)finish();};
    function finish(){cancelFrame?.();document.removeEventListener("visibilitychange",visibility);unavailable?.();}
    if(unavailable){
      if(!display||document.hidden)unavailable();
      else{
        cancelFrame=quadFrames.afterNextDrawOpportunity(finish);
        document.addEventListener("visibilitychange",visibility);
      }
    }
    return ()=>{
      cancelFrame?.();if(unavailable)document.removeEventListener("visibilitychange",visibility);
      mountedGhost.current=undefined;
      if(unavailable)queueMicrotask(()=>{if(mountedGhost.current!==ghost)unavailable();});
      display?.setNativeBatchGhost();quadFrames.invalidate();
    };
  },[visible,kernelRead?.view,kernelViewportV2?.view,kernelViewportV2?.nativePreview,quadFrames,staged]);
  useEffect(()=>{
    const display=kernelDisplayRef.current;
    display?.setCornerPreview(kernelViewportV2?.view,kernelViewportV2?.curve?.preview);
    quadFrames.invalidate();
    return ()=>{display?.setCornerPreview();quadFrames.invalidate();};
  },[sceneVisibility,kernelRead?.view,kernelViewportV2?.view,kernelViewportV2?.curve?.preview,quadFrames]);
  useEffect(() => {
    kernelDisplayRef.current?.pointDisplay.highlight(exactMarqueeSelectionV2?.points??[]);
    kernelDisplayRef.current?.setExactSelectionV2(kernelViewportV2?.view,exactSelectionV2,exactMarqueeSelectionV2,exactSelectionIntentV2,exactSubObjectsV2,exactDrawingOccurrencesV2);
    quadFrames.invalidate();
  // A changed legacy view also replaces the resident display objects.
  }, [sceneVisibility,kernelRead?.view,kernelViewportV2?.view,exactSelectionV2,exactMarqueeSelectionV2,exactSelectionIntentV2,exactSubObjectsV2,exactDrawingOccurrencesV2,quadFrames]);
  useEffect(() => {
    kernelDisplayRef.current?.setEditIsolationV2(kernelViewportV2?.view,exactEditIsolationV2);
    quadFrames.invalidate();
  }, [sceneVisibility,kernelRead?.view,kernelViewportV2?.view,exactEditIsolationV2,quadFrames]);
  useEffect(() => {
    kernelDisplayRef.current?.setExactCurveHighlightV2(kernelViewportV2?.view,kernelViewportV2?.curve?.readLease,
      kernelViewportV2?.curve?.selected,exactMarqueeSelectionV2?.curves);
    quadFrames.invalidate();
  }, [sceneVisibility,kernelRead?.view,kernelViewportV2?.view,kernelViewportV2?.curve,exactMarqueeSelectionV2,quadFrames]);
}
