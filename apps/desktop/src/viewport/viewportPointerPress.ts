import {exactBatchPostSelectV2,exclusiveComponentPick} from "./viewportPickController";
import { isCurrentViewportGesture, viewportInteractionGeneration, viewportInteractionProfile } from "../rhino/interactionPreference";
import { createWorkspaceGroupClickSeries } from "../rhino/workspaceInteractionDraft";
import * as THREE from "three";
import { applyPaneMouseProfile,settleCameraForExactPick } from "./cameraController";
import { isSubObjectPick, sketchUpSelectModifier } from "./selectionGesture";
import { isOrbitDrag, shouldCtrlDolly, type InteractionProfile } from "./interactionProfile";
import type { NativeBlockClickV2, PointerFlowHost } from "./viewportPointerPorts";

export function createPointerPress(
  host: Pick<PointerFlowHost,
    "sessionRef" | "paneAtClient" | "activePaneRef" | "pickMeshAndCurveAt" | "pickLightOrAnnotationAt" | "callbacksRef" |
    "pointerOwner" | "CAD_DISPLAY_PILOT" | "downInfoRef" | "setActivePanePreset" | "rendererRef" |
    "panesRef" | "ctrlDollyRef" | "updateControlsEnabled" | "gumballRef" | "setGumballCopy" |
    "nativeSubDRef" | "pointsOnRef" | "pickGripAt" | "ndcForClient" | "gripDragRef" | "activeGripRef" |
    "hoverGripMeshRef" | "refreshGripColors" | "kernelBinding" | "exactBinding" | "recordsRef" |
    "packedProofScope" | "packedProofRead" | "pickCurvesRef" | "lockedRef" | "lockedCurveRef" |
    "selectionFilterRef" | "renderTokenRef" | "pickCameraKey" | "cadPilotByRenderer"
  >,
  wrap: HTMLDivElement, groupClicks: ReturnType<typeof createWorkspaceGroupClickSeries<NativeBlockClickV2>>, cancelRefresh: () => void,
) {
  const {
    sessionRef, paneAtClient, activePaneRef, pickMeshAndCurveAt, pickLightOrAnnotationAt, callbacksRef, pointerOwner,
    CAD_DISPLAY_PILOT, downInfoRef, setActivePanePreset, rendererRef, panesRef, ctrlDollyRef,
    updateControlsEnabled, gumballRef, setGumballCopy, nativeSubDRef, pointsOnRef, pickGripAt,
    ndcForClient, gripDragRef, activeGripRef, hoverGripMeshRef, refreshGripColors, kernelBinding,
    exactBinding, recordsRef, packedProofScope, packedProofRead, pickCurvesRef, lockedRef,
    lockedCurveRef, selectionFilterRef, renderTokenRef, pickCameraKey, cadPilotByRenderer,
  } = host;
  const onContextMenu = (e: Event) => e.preventDefault();

  /* Q-22B: double-click enters/exits group & block edit mode. The
     closer of the picked mesh/curve wins; an empty-space double-click
     reports null so App can exit the active edit context. */
  const onDoubleClick = (e: MouseEvent) => {
    if(viewportInteractionProfile()==="sketchup"&&callbacksRef.current.onPaintNativeAppearance){groupClicks.retire();return;}
    if(exclusiveComponentPick(exactBinding.current)||exactBinding.current?.controls?.current()||sessionRef.current || !groupClicks.consume(viewportInteractionGeneration()))return;
    const pane = paneAtClient(e.clientX, e.clientY) ?? activePaneRef.current;
    const picked = pickMeshAndCurveAt(e.clientX, e.clientY, pane);
    const hitId =
      picked.meshId && picked.curveId
        ? picked.meshDistance <= picked.curveDistance
          ? picked.meshId
          : picked.curveId
        : (picked.meshId ?? picked.curveId);
    if (callbacksRef.current.onDoubleClickAnnotation) {
      const {annotationId, dotOverlay} = pickLightOrAnnotationAt(e.clientX, e.clientY, pane);
      if (annotationId && (dotOverlay || !hitId) && callbacksRef.current.onDoubleClickAnnotation(annotationId)) return;
    }
    const exact=exactBinding.current;
    const [first,second]=groupClicks.receipts();
    if(first||second){
      if(first&&second&&exact?.blockEdit&&exact.view===first.view&&first.view===second.view&&
        first.pick.instanceId===second.pick.instanceId&&first.pick.objectId===second.pick.objectId&&
        first.pane===pane&&second.pane===pane&&first.cameraKey===second.cameraKey&&second.cameraKey===pickCameraKey(pane)&&
        Math.hypot(first.at[0]-e.clientX,first.at[1]-e.clientY)<5&&Math.hypot(second.at[0]-e.clientX,second.at[1]-e.clientY)<5&&
        e.target===rendererRef.current?.domElement&&
        !e.altKey&&!e.ctrlKey&&!e.metaKey&&!e.shiftKey){
        const current=exact.blockEdit.readLease();
        if(current?.documentId===exact.view.documentId&&current.revision===exact.view.revision){
          // Drill into an enclosing group first before entering the nested block.
          if(exact.groupEdit?.doubleClick(exact.view))return;
          exact.blockEdit.picked(second.pick);
        }
      }
      return;
    }
    if(rendererRef.current?.domElement&&e.target!==rendererRef.current.domElement)return;
    if(exact?.groupEdit?.doubleClick(exact.view))return;
    callbacksRef.current.onDoubleClickMesh?.(hitId);
  };

  /* Middle-click must never start browser autoscroll. */
  const onMouseDownCapture = (e: MouseEvent) => {
    if (e.button === 1) e.preventDefault();
  };

  /* Capture phase on the wrapper runs BEFORE OrbitControls (listeners
     on the canvas itself), so the hovered pane is routed first and
     Ctrl+RMB dolly can disable the orbit controls before they ever
     see the gesture. */
  let capturedProfile: InteractionProfile = "rhino";
  let capturedGeneration=-1;
  const macOS = /^Mac/.test(window.navigator.platform);
  const onDownCapture = (e: PointerEvent) => {
    if (pointerOwner.mode !== "idle") {
      if(CAD_DISPLAY_PILOT){
        const down = downInfoRef.current;
        if (down?.selectedCadTopPan && (!pointerOwner.owns("canvas", e.pointerId) || e.buttons !== 2))
          down.selectedCadTopPan = undefined;
      }
      return;
    }
    cancelRefresh();
    const pane = paneAtClient(e.clientX, e.clientY);
    if (pane) setActivePanePreset(pane);
    if (e.button === 1) e.preventDefault();
    capturedProfile=viewportInteractionProfile();
    capturedGeneration=viewportInteractionGeneration();
    const canvas = rendererRef.current?.domElement;
    if (e.button === 0 && canvas && e.target === canvas)
      canvas.focus({ preventScroll: true });
    const active = panesRef.current.get(pane ?? activePaneRef.current);
    if (active) applyPaneMouseProfile(active.controls, active.preset, capturedProfile);
    if(active&&e.button===0&&e.target===canvas&&!e.altKey&&exactBinding.current&&
        (exactBinding.current.orderedPicking||(capturedProfile==="rhino"&&(e.ctrlKey||e.metaKey)&&e.shiftKey)))settleCameraForExactPick(active);
    if (shouldCtrlDolly(capturedProfile, e)) {
      ctrlDollyRef.current = { pane: pane ?? activePaneRef.current, lastY: e.clientY, pointerId: e.pointerId };
      updateControlsEnabled();
      e.preventDefault();
    }
  };

  /* Bubble phase on the wrapper. The Rhino Gumball consumes its own
     pointerdown on the canvas (stopImmediatePropagation before
     OrbitControls), so a handle grab normally never reaches here;
     the dragging check below stays as a safety net. */
  const onDown = (e: PointerEvent) => {
    if(pointerOwner.mode!=="idle" || !isCurrentViewportGesture(capturedGeneration)) return;
    const pane = paneAtClient(e.clientX, e.clientY) ?? activePaneRef.current;
    const rect = wrap.getBoundingClientRect();
    const interactiveAtDown =
      sessionRef.current!==null&&sessionRef.current.options.__selecting!=="Yes"&&!exactBatchPostSelectV2(sessionRef.current);
    const grabbedGumball = !interactiveAtDown && !!gumballRef.current?.dragging;
    if (grabbedGumball && (e.altKey || e.ctrlKey)) setGumballCopy(true);
    let pickedId: string | null = null;
    let pickedCurveId: string | null = null;
    let startedOnGrip = false;
    const ctrlKey = e.ctrlKey || e.metaKey;
    const gumballRightHit = e.button === 2 && !e.altKey && !ctrlKey && !e.shiftKey &&
      !interactiveAtDown && !sessionRef.current && !grabbedGumball &&
      !!gumballRef.current?.pick(e.clientX, e.clientY);
    const exclusive=exclusiveComponentPick(exactBinding.current);
    const edgeFeaturePick=exactBinding.current?.componentPicking==="edge";
    const faceFeaturePick=exactBinding.current?.componentPicking==="face"&&(ctrlKey||exclusive);
    const ctrlShiftSub = e.button === 0 && !interactiveAtDown && !grabbedGumball &&
      (edgeFeaturePick||faceFeaturePick||isSubObjectPick({ctrlKey,shiftKey:e.shiftKey},capturedProfile,!!nativeSubDRef.current.postSelect));
    const exactComponentDrag = ctrlShiftSub && (edgeFeaturePick||faceFeaturePick||(capturedProfile==="rhino"&&ctrlKey&&e.shiftKey)) && !e.altKey &&
      !sessionRef.current && !nativeSubDRef.current.postSelect && !!exactBinding.current?.pickedComponents && !!exactBinding.current.view.caches.length;
    // PointsOn grips never claim an idle edge marquee chord.
    let pendingGrip: { handle: NonNullable<ReturnType<typeof pickGripAt>>; plane: THREE.Plane; pointerStart: THREE.Vector3; gripStart: THREE.Vector3 } | null = null;
    if (e.button === 0 && !grabbedGumball && !interactiveAtDown && pointsOnRef.current && !exclusive && !exactComponentDrag &&
        !(ctrlShiftSub && ctrlKey && e.shiftKey && !sessionRef.current &&
          !nativeSubDRef.current.postSelect && nativeSubDRef.current.mode !== "face" &&
          nativeSubDRef.current.mode !== "vertex" && callbacksRef.current.onSelectComponentEdges)) {
      const grip = pickGripAt(e.clientX, e.clientY, pane);
      const paneState = grip ? panesRef.current.get(pane) : undefined;
      if (grip && paneState) {
        const camDir = new THREE.Vector3();
        paneState.camera.getWorldDirection(camDir);
        const ndc = ndcForClient(e.clientX, e.clientY, pane);
        if (!ndc) return;
        const ray = new THREE.Raycaster();
        ray.setFromCamera(ndc, paneState.camera);
        const gripStart = grip.mesh.position.clone();
        const plane = new THREE.Plane().setFromNormalAndCoplanarPoint(camDir, gripStart);
        const pointerStart = ray.ray.intersectPlane(plane, new THREE.Vector3());
        if (!pointerStart) return;
        pendingGrip = { handle: grip, plane, pointerStart, gripStart };
        startedOnGrip = true;
      }
    }
    /* One combined pick (was pickAt + pickCurveAt = two full-scene
       mesh+curve raycasts). Kept for validated reuse at pointerup. */
    let downPick: ReturnType<typeof pickMeshAndCurveAt> | null = null;
    const appearancePaint = e.button === 0 && !ctrlKey && !e.shiftKey && !e.altKey &&
      !exclusive && !interactiveAtDown && !grabbedGumball && !startedOnGrip && capturedProfile === "sketchup"
      ? callbacksRef.current.onPaintNativeAppearance : undefined;
    const appearanceSample = !appearancePaint && e.button === 0 && !ctrlKey && !e.shiftKey && !e.altKey &&
      !exclusive && !interactiveAtDown && !grabbedGumball && !startedOnGrip && capturedProfile === "sketchup"
      ? callbacksRef.current.onSampleMeshAppearance : undefined;
    if (e.button === 0 && !grabbedGumball && !interactiveAtDown && !startedOnGrip && !appearanceSample && !appearancePaint) {
      downPick = pickMeshAndCurveAt(e.clientX, e.clientY, pane);
      pickedId = downPick.meshId;
      pickedCurveId = downPick.curveId;
    }
    if(!pointerOwner.begin(e.button!==0 ? "orbiting" : interactiveAtDown ? "picking" : "selecting",e.pointerId)) return;
    if (pendingGrip) {
      gripDragRef.current = { handle: pendingGrip.handle, plane: pendingGrip.plane, pane, pointerId: e.pointerId, pointerStart: pendingGrip.pointerStart, gripStart: pendingGrip.gripStart };
      activeGripRef.current = {
        targetKind: pendingGrip.handle.targetKind,
        targetId: pendingGrip.handle.targetId,
        pointIndex: pendingGrip.handle.pointIndex,
      };
      hoverGripMeshRef.current = pendingGrip.handle.mesh;
      refreshGripColors();
      updateControlsEnabled();
    }
    downInfoRef.current = {
      kernelViewAtDown:kernelBinding.current?.view, exactViewAtDown:exactBinding.current?.view,
      exactComponentAtDown:exclusive?exactBinding.current:undefined,
      appearanceSample, appearancePaint, appearanceCameraKey:appearancePaint?pickCameraKey(pane):undefined,
      interactionProfile: capturedProfile,
      interactionGeneration:capturedGeneration,
      sessionAtDown: sessionRef.current,
      button: e.button,
      navigationDragged: false,
      navigationModified: e.button===2&&(ctrlKey||e.shiftKey||e.altKey),
      contextStart: e.button === 2 && !e.altKey && !sessionRef.current && !grabbedGumball && !gumballRightHit &&
        callbacksRef.current.onOpenViewportMenu ? e.timeStamp : undefined,
      orbitRecords: isOrbitDrag(capturedProfile, e) ? recordsRef.current : undefined,
      startX: e.clientX,
      startY: e.clientY,
      relX: e.clientX - rect.left,
      relY: e.clientY - rect.top,
      pane,
      shiftKey: e.shiftKey,
      ctrlKey,
      selectionCtrlKey: capturedProfile === "sketchup" ? sketchUpSelectModifier(e,macOS) : ctrlKey,
      ctrlShift: ctrlShiftSub, exactComponentDrag,
      edgeRecords: ctrlShiftSub && ctrlKey && e.shiftKey && !e.altKey && !!pane &&
        !startedOnGrip && !sessionRef.current && !nativeSubDRef.current.postSelect &&
        nativeSubDRef.current.mode !== "face" && nativeSubDRef.current.mode !== "vertex" &&
        callbacksRef.current.onSelectComponentEdges ? recordsRef.current : undefined,
      startedOnGumball: grabbedGumball,
      startedOnGumballRight: gumballRightHit,
      startedOnMeshId: pickedId,
      startedOnCurveId: pickedCurveId,
      startedOnEmpty:
        e.button === 0 &&
        !interactiveAtDown &&
        !grabbedGumball &&
        !startedOnGrip &&
        !appearanceSample && !appearancePaint &&
        pickedId === null &&
        pickedCurveId === null &&
        !ctrlShiftSub,
      marquee: false,
      interactive: interactiveAtDown,
      packedProofAtDown:packedProofScope.current.enabled ? packedProofRead.current?.()??undefined : undefined,
      facePlane: sessionRef.current?.facePlane,
      startedOnGrip,
      pickedMeshDistance: downPick?.meshDistance,
      pickedCurveDistance: downPick?.curveDistance,
      pickReuse: downPick
        ? {
            records: recordsRef.current,
            pickCurves: pickCurvesRef.current,
            locked: lockedRef.current,
            lockedCurves: lockedCurveRef.current,
            filter: selectionFilterRef.current,
            renderToken: renderTokenRef.current,
            cameraKey: pickCameraKey(pane),
          }
        : undefined,
    };
    if(CAD_DISPLAY_PILOT&&downInfoRef.current.orbitRecords&&rendererRef.current&&
      cadPilotByRenderer?.get(rendererRef.current)?.pilot?.curves&&pane==="top"&&capturedProfile==="rhino"&&
      e.isTrusted&&e.pointerType==="mouse"&&e.isPrimary&&e.buttons===2&&
      e.target===rendererRef.current.domElement&&!sessionRef.current&&!grabbedGumball&&!startedOnGrip)
      downInfoRef.current.selectedCadTopPan=true;
  };
  return {
    onContextMenu, onDoubleClick, onMouseDownCapture, onDownCapture, onDown,
  };
}
