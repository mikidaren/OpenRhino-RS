import {exactBatchPostSelectV2,exclusiveComponentPick,COMMAND_EDGE_PICK_PX} from "./viewportPickController";
import {exactGroupEntityIdsV2} from "../app/exactGroupEditV2";
import { isPlatformFunctionKey } from "../app/platformKeys";
import * as THREE from "three";
import { dollyPaneByDragDelta } from "./cameraController";
import type { PointerFlowHost } from "./viewportPointerPorts";
import type { createPointerHover } from "./viewportPointerHover";

export function createPointerMove(
  host: Pick<PointerFlowHost,
    "downInfoRef" | "paneAtClient" | "activePaneRef" | "gumballDraggingRef" | "setActivePanePreset" |
    "pointerOwner" | "CAD_DISPLAY_PILOT" | "ctrlDollyRef" | "panesRef" | "gripDragRef" | "ndcForClient" |
    "gripHandlesRef" | "refreshGripColors" | "syncControlPolygon" | "callbacksRef" | "sessionRef" |
    "recordsRef" | "canPaintOnlyMarquee" | "isPlainMarqueePointer" | "pickCameraKey" |
    "pickLightOrAnnotationAt" | "setMarquee" | "isDomOnlyMarqueeMove" | "pointsOnRef" | "pickGripAt" |
    "hoverGripMeshRef" | "emitCursorMove" | "setHoverScreen" | "setHoverSnap" | "smartTrack" |
    "clearPickMarker" | "exactBinding" | "kernelDisplayRef" | "modelRayAt" | "pickCurvesRef" |
    "lockedCurveRef" | "lockedRef" | "exactUi" | "layoutRef" | "rendererRef" | "passesSelectionFilter" | "selectionFilterRef"
  >,
  wrap: HTMLDivElement, { refreshAfterNavigation, cancelRefresh, hoverAt, onLeave }: Pick<ReturnType<typeof createPointerHover>, "refreshAfterNavigation" | "cancelRefresh" | "hoverAt" | "onLeave">,
) {
  const {
    downInfoRef, paneAtClient, activePaneRef, gumballDraggingRef, setActivePanePreset, pointerOwner,
    CAD_DISPLAY_PILOT, ctrlDollyRef, panesRef, gripDragRef, ndcForClient, gripHandlesRef,
    refreshGripColors, syncControlPolygon, callbacksRef, sessionRef, recordsRef,
    canPaintOnlyMarquee, isPlainMarqueePointer, pickCameraKey, pickLightOrAnnotationAt, setMarquee,
    isDomOnlyMarqueeMove, pointsOnRef, pickGripAt, hoverGripMeshRef, emitCursorMove, setHoverScreen,
    setHoverSnap, smartTrack, clearPickMarker, exactBinding, kernelDisplayRef, modelRayAt,
    pickCurvesRef, lockedCurveRef,lockedRef,exactUi, layoutRef, rendererRef, passesSelectionFilter, selectionFilterRef,
  } = host;
  // Do not resume a display optimization in a mixed gesture after releasing
  // a key. Existing navigation still owns input; this only retires receipts.
  const interruptSunOrbit = () => {
    const down = downInfoRef.current;
    if (down?.button === 2 && down.orbitRecords) down.sunOrbitInterrupted = true;
  };

  const onOrbitKey = (event: KeyboardEvent) => {
    const down=downInfoRef.current;
    if(down?.button===2&&(event.shiftKey||event.ctrlKey||event.metaKey||event.altKey))down.navigationModified=true;
    if (!isPlatformFunctionKey(event)) interruptSunOrbit();
  };

  /* Wheel over a pane routes zoom to that pane's camera
     (its OrbitControls does the actual smooth dolly). */
  const onWheelCapture = (e: WheelEvent) => {
    interruptSunOrbit();
    if (!downInfoRef.current) refreshAfterNavigation(e);
    const pane = paneAtClient(e.clientX, e.clientY);
    if (pane && pane !== activePaneRef.current && !downInfoRef.current && !gumballDraggingRef.current) {
      setActivePanePreset(pane);
    }
  };

  const onMove = (e: PointerEvent) => {
    if(pointerOwner.mode!=="idle" && !pointerOwner.owns("canvas",e.pointerId))return;
    cancelRefresh();
    const down = downInfoRef.current;
    if (CAD_DISPLAY_PILOT&&down?.selectedCadTopPan && (!e.isTrusted || e.pointerType !== "mouse" || !e.isPrimary))
      down.selectedCadTopPan = undefined;
    if (down?.button === 2 && (e.buttons !== 2 || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey)) {
      if(e.shiftKey||e.ctrlKey||e.metaKey||e.altKey)down.navigationModified=true;
      interruptSunOrbit();
    }
    if (down && (down.button === 1 || down.button === 2)
        && Math.hypot(e.clientX - down.startX, e.clientY - down.startY) >= 4) {
      down.navigationDragged = true;
    }

    /* Camera orbit/pan drag (RMB/MMB): OrbitControls owns this gesture.
       The branches below would all no-op for it (marquee/grip need LMB,
       hover needs no active down), so bail before any pick or React
       state work. Ctrl+RMB dolly is intercepted just below. */
    if (down && down.button !== 0 && !ctrlDollyRef.current) return;

    /* Ctrl + RMB vertical dolly (smooth zoom) */
    if (ctrlDollyRef.current && down && down.button === 2) {
      const paneState = panesRef.current.get(ctrlDollyRef.current.pane);
      if (paneState) {
        const dy = e.clientY - ctrlDollyRef.current.lastY;
        ctrlDollyRef.current.lastY = e.clientY;
        dollyPaneByDragDelta(paneState, dy);
      }
      return;
    }

    /* PointsOn grip drag: intersect the drag ray with the camera-facing
       plane through the grip and report the live position upstream. */
    if (gripDragRef.current && down?.startedOnGrip && e.pointerId === gripDragRef.current.pointerId) {
      const drag = gripDragRef.current;
      const ndc = ndcForClient(e.clientX, e.clientY, drag.pane);
      const paneState = panesRef.current.get(drag.pane);
      if (ndc && paneState) {
        const ray = new THREE.Raycaster();
        ray.setFromCamera(ndc, paneState.camera);
        const hit = new THREE.Vector3();
        if (ray.ray.intersectPlane(drag.plane, hit)) {
          // Use the original pointer delta: a hit anywhere on the grip should not recenter it.
          if (!drag.moved && hit.equals(drag.pointerStart)) return;
          hit.sub(drag.pointerStart).add(drag.gripStart);
          drag.handle.mesh.position.copy(hit);
          /* Overlay may have been rebuilt mid-drag by the parent update:
             glue the current grip (same identity) and ride along on it. */
          const current = gripHandlesRef.current.find(
            (h) =>
              h.targetKind === drag.handle.targetKind &&
              h.targetId === drag.handle.targetId &&
              h.pointIndex === drag.handle.pointIndex,
          );
          if (current && current.mesh !== drag.handle.mesh) {
            current.mesh.position.copy(hit);
            drag.handle = current;
            refreshGripColors();
          }
          syncControlPolygon(drag.handle, hit);
          const firstMove = !drag.moved;
          drag.moved = true;
          callbacksRef.current.onMoveControlPoint?.(drag.handle.targetKind, drag.handle.targetId, drag.handle.pointIndex, [
            hit.x,
            hit.y,
            hit.z,
          ], firstMove);
        }
      }
      return;
    }

    if (down?.button===0 && e.buttons===1 && down.interactive &&
        down.sessionAtDown===sessionRef.current && sessionRef.current?.exactCurveConstruction?.dragToPick) {
      if (paneAtClient(e.clientX,e.clientY)===down.pane)
        hoverAt(e.clientX,e.clientY,down.pane,e.shiftKey,wrap.getBoundingClientRect(),false);
      return;
    }

    /* Left-drag on empty space: window / crossing marquee */
    if (
      down &&
      down.button === 0 &&
      !down.interactive &&
      (!sessionRef.current || (down.sessionAtDown===sessionRef.current&&exactBatchPostSelectV2(sessionRef.current)?.()) ||
        (sessionRef.current.cellPostSelect && sessionRef.current.options.__selecting === "Yes")) &&
      !down.startedOnGumball &&
      (down.appearancePaint || down.exactComponentDrag || (!down.ctrlShift && down.startedOnEmpty) ||
        (down.edgeRecords && down.edgeRecords === recordsRef.current && !!callbacksRef.current.onSelectComponentEdges))
    ) {
      const dist = Math.hypot(e.clientX - down.startX, e.clientY - down.startY);
      if (dist >= (down.ctrlShift ? 6 : 5)) {
        if (!down.marquee && canPaintOnlyMarquee(down) && isPlainMarqueePointer(e)) {
          // The first move still invalidates. Reuse the down ray only at
          // the same view and exclude light/annotation starts as well.
          if (down.pickReuse?.cameraKey === pickCameraKey(down.pane)) {
            const aux = pickLightOrAnnotationAt(down.startX, down.startY, down.pane);
            if (!aux.lightId && !aux.annotationId) down.domOnlyMarquee = true;
          }
        }
        down.marquee = true;
        const rect = wrap.getBoundingClientRect();
        setMarquee({
          startX: down.relX,
          startY: down.relY,
          curX: e.clientX - rect.left,
          curY: e.clientY - rect.top,
        }, isDomOnlyMarqueeMove(e));
      }
      return;
    }

    /* Hover: route to the pane under the cursor + live CPlane cursor.
       During an interactive session this instead drives the Osnap /
       Ortho / height rubber-band point via onViewportHoverPoint. */
    if (e.buttons === 0 && !down) {
      const rect = wrap.getBoundingClientRect();
      const inside =
        e.clientX >= rect.left &&
        e.clientX < rect.right &&
        e.clientY >= rect.top &&
        e.clientY < rect.bottom;
      if (inside) {
        const pane = paneAtClient(e.clientX, e.clientY);
        if (pane && pane !== activePaneRef.current) setActivePanePreset(pane);
        /* Gold PointsOn grip under the cursor (hover affordance). */
        if (pointsOnRef.current && !sessionRef.current) {
          const grip = pickGripAt(e.clientX, e.clientY, pane ?? activePaneRef.current);
          const hoverMesh = grip?.mesh ?? null;
          if (hoverMesh !== hoverGripMeshRef.current) {
            hoverGripMeshRef.current = hoverMesh;
            refreshGripColors();
          }
        }
        const typed=exactBinding.current,display=kernelDisplayRef.current;
        if(exclusiveComponentPick(typed)&&typed&&display&&(!sessionRef.current||sessionRef.current.exactComponentPostSelect?.())){
          const entry=pane&&panesRef.current.get(pane);
          let pick;
          if(entry&&pane&&e.target===rendererRef.current?.domElement&&!e.altKey){
            const ray=modelRayAt(e.clientX,e.clientY,pane),{camera,target}=entry;
            const h=rect.height/(layoutRef.current==="4view"?2:1);
            const pixelWorld=camera instanceof THREE.OrthographicCamera?(camera.top-camera.bottom)/camera.zoom/h:
              2*camera.position.distanceTo(target)*Math.tan(camera.fov*Math.PI/360)/camera.zoom/h;
            const edge=typed.componentPicking==="edge";
            const hit=ray&&display.pickV2(typed,ray,camera,[...recordsRef.current.map(r=>r.object),...pickCurvesRef.current],
              true,edge?COMMAND_EDGE_PICK_PX*pixelWorld:0,false,edge?{px:COMMAND_EDGE_PICK_PX,paneHeight:h}:undefined);
            const candidate=hit&&hit.pick,scope=typed.groupEdit?.current(typed.view);
            if(candidate&&!lockedRef.current.includes(candidate.bodyId)&&!exactUi.current.hiddenMeshIds.includes(candidate.bodyId)&&
                (!scope||exactGroupEntityIdsV2(typed.view,[candidate.bodyId],scope).length))pick=candidate;
          }
          display.setComponentHoverV2(typed,pick);setHoverSnap(null);return;
        }
        display?.setComponentHoverV2();
        if (sessionRef.current) {
          if(pane)hoverAt(e.clientX,e.clientY,pane,e.shiftKey,rect);
          else onLeave();
        } else {
          emitCursorMove(e.clientX, e.clientY, pane ?? activePaneRef.current);
          const binding=exactBinding.current,curve=binding?.curve;
          if(binding&&curve?.hovering?.()){
            const display=kernelDisplayRef.current,entry=pane&&panesRef.current.get(pane);
            if(!entry||!pane||!display||e.target!==rendererRef.current?.domElement||e.altKey||e.ctrlKey||e.metaKey||e.shiftKey||
                !passesSelectionFilter("curve",selectionFilterRef.current)){
              curve.hover?.();return;
            }
            const ray=modelRayAt(e.clientX,e.clientY,pane), {camera,target}=entry;
            const h=rect.height/(layoutRef.current==="4view"?2:1);
            const pixelWorld=camera instanceof THREE.OrthographicCamera ? (camera.top-camera.bottom)/camera.zoom/h :
              2*camera.position.distanceTo(target)*Math.tan(camera.fov*Math.PI/360)/camera.zoom/h;
            const hit=ray&&display.pickExactCurveV2(binding.view,curve.readLease,ray,camera,
              [...recordsRef.current.map(r=>r.object),...pickCurvesRef.current],true,8*pixelWorld,{px:8,paneHeight:h});
            const pick=hit&&hit.pick,point=hit&&hit.point;
            const valid=pick&&point&&!lockedCurveRef.current.includes(pick.entityId)&&
              binding.mintCurveAuthority(pick,()=>display.ownsExactCurvePickV2(binding.view,curve.readLease,pick));
            curve.hover?.(valid?{pick,point}:undefined);
          }
        }
      } else if (sessionRef.current) {
        kernelDisplayRef.current?.setComponentHoverV2();
        setHoverScreen(null);
        setHoverSnap(null);
        smartTrack.hideHud();
        clearPickMarker();
      } else {
        kernelDisplayRef.current?.setComponentHoverV2();
        const curve=exactBinding.current?.curve;
        if(curve?.hovering?.())curve.hover?.();
      }
    }
  };
  return {
    onOrbitKey, onWheelCapture, onMove,
  };
}
