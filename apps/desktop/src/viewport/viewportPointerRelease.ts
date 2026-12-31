import {createNativePaintClickSeries} from "./nativePaintGestures";
import { protectedObjectRay } from "./protectedObjectRay";
import { exactBatchPostSelectV2, exclusiveComponentPick, pickKernelAt, publishMarqueeSelection } from "./viewportPickController";
import { validAxisPreview } from "./sketchAxis";
import { isCurrentViewportGesture } from "../rhino/interactionPreference";
import { createWorkspaceGroupClickSeries } from "../rhino/workspaceInteractionDraft";
import { pickRectanglePencilRim } from "./rectanglePencilRim";
import * as THREE from "three";
import type { CameraPreset, SnapHit } from "../types/blueprint";
import { selectionMode } from "./selectionGesture";
import { viewportRightAction } from "./viewportContext";
import { opensMiddlePopup } from "./interactionProfile";
import type { DownInfo, NativeBlockClickV2, PointerFlowHost } from "./viewportPointerPorts";

export function createPointerRelease(
  host: Pick<PointerFlowHost,
    "exactBinding" | "kernelBinding" | "panesRef" | "kernelDisplayRef" | "rendererRef" | "sessionRef" |
    "nativeSubDRef" | "previewGroupRef" | "lockedCurveRef" | "lockedRef" | "modelRayAt" | "recordsRef" |
    "pickCurvesRef" | "layoutRef" | "paneAtClient" | "pickCameraKey" | "passesSelectionFilter" |
    "selectionFilterRef" | "pointerOwner" | "downInfoRef" | "ctrlDollyRef" | "setMarquee" |
    "finishGripDrag" | "updateControlsEnabled" | "callbacksRef" | "contextHitAt" | "packedProofRead" |
    "pickMeshAndCurveAt" | "lastHoverPickRef" | "cplaneRef" | "axisLock" | "packedProofScope" |
    "aidsRef" | "computeInteractivePoint" | "sketchPullRef" | "pencilReferenceClipped" |
    "frontRectangleRegionAt" | "curveCoversRectangleRim" | "setHoverSnap" | "setHoverScreen" |
    "cacheHoverPick" | "pickSubObjectAt" | "singlePhysicalEdge" | "renderTokenRef" |
    "pickLightOrAnnotationAt" | "pickComponentEdges" | "computeMarqueeSelection" |
    "computeMarqueeCurveSelection" | "computeAssetMarqueeSelection" | "onAssetMarquee" | "containerSize" | "exactUi" | "paneRectForPreset" | "referenceInputs" | "osnapSuspended" | "activeRhinoDirection" | "activeRhinoElevator" | "beginRhinoElevator" | "clearRhinoElevator" | "onOpenGumballMenu"
  >,
  wrap: HTMLDivElement, groupClicks: ReturnType<typeof createWorkspaceGroupClickSeries<NativeBlockClickV2>>, refreshAfterNavigation: (event: MouseEvent) => void, onElevatorBegin?: (pane: CameraPreset) => void,
) {
  const {
    exactBinding, kernelBinding, panesRef, kernelDisplayRef, rendererRef, sessionRef, nativeSubDRef,
    previewGroupRef, lockedCurveRef, lockedRef, modelRayAt, recordsRef, pickCurvesRef, layoutRef,
    paneAtClient, pickCameraKey, passesSelectionFilter, selectionFilterRef, pointerOwner,
    downInfoRef, ctrlDollyRef, setMarquee, finishGripDrag, updateControlsEnabled, callbacksRef,
    contextHitAt, packedProofRead, pickMeshAndCurveAt, lastHoverPickRef, cplaneRef, axisLock,
    packedProofScope, aidsRef, computeInteractivePoint, sketchPullRef, pencilReferenceClipped,
    frontRectangleRegionAt, curveCoversRectangleRim, setHoverSnap, setHoverScreen, cacheHoverPick,
    pickSubObjectAt, singlePhysicalEdge, renderTokenRef, pickLightOrAnnotationAt,
    pickComponentEdges, computeMarqueeSelection, computeMarqueeCurveSelection, containerSize,
    exactUi, paneRectForPreset, referenceInputs, osnapSuspended, activeRhinoDirection, activeRhinoElevator, beginRhinoElevator, clearRhinoElevator, onOpenGumballMenu,
  } = host;
  const paintClicks=createNativePaintClickSeries();
  const pickOwnedGeometry=(e:PointerEvent,down:DownInfo,intent:"body"|"subObject")=>{
    const current=exactBatchPostSelectV2(sessionRef.current),publish=exactUi.current.onExactMarquee;
    return pickKernelAt({
      exact:exactBinding.current,legacy:kernelBinding.current,pane:panesRef.current.get(down.pane),
      display:kernelDisplayRef.current,canvas:rendererRef.current?.domElement,
      interactive:sessionRef.current,subDPostSelect:nativeSubDRef.current.postSelect,
      componentSelection:sessionRef.current?.exactComponentPostSelect,
      batchSelection:current&&publish?{current,publish}:undefined,wholeSelection:publish,
      expandGroups:(hits,allowBody,allowCurve)=>{
        const binding=exactBinding.current;
        return binding&&kernelDisplayRef.current?.expandExactGroupSelectionV2(binding,hits,allowBody,allowCurve)||hits;
      },
      hasPreview:!!previewGroupRef.current?.children.length,
      lockedCurves:[...lockedCurveRef.current,...exactUi.current.hiddenCurveIds],
      lockedBodies:[...lockedRef.current,...exactUi.current.hiddenMeshIds],modelRayAt,
      ordinary:()=>[...recordsRef.current.map(r=>r.object),...pickCurvesRef.current],
      paneHeight:()=>{const r=wrap.getBoundingClientRect();return paneRectForPreset(down.pane,r.width,r.height).height;},
      paneAtClient,pickCameraKey,allows:kind=>passesSelectionFilter(kind,selectionFilterRef.current),
    },e,down,intent);
  };

  const pickBlockClick=(e:PointerEvent,down:DownInfo)=>{
    const binding=exactBinding.current, display=kernelDisplayRef.current, cameraKey=down.pickReuse?.cameraKey;
    if(!binding?.blockEdit||!display||binding.view!==down.exactViewAtDown||e.target!==rendererRef.current?.domElement||
      e.altKey||down.sessionAtDown||previewGroupRef.current?.children.length||
      !cameraKey||cameraKey!==pickCameraKey(down.pane)||paneAtClient(e.clientX,e.clientY)!==down.pane)return false;
    const pane=panesRef.current.get(down.pane), ray=modelRayAt(e.clientX,e.clientY,down.pane);
    if(!pane||!ray)return false;
    const {camera,target}=pane;
    const unitsPerFrame=camera instanceof THREE.OrthographicCamera?(camera.top-camera.bottom)/camera.zoom:
      2*camera.position.distanceTo(target)*Math.tan(camera.fov*Math.PI/360)/camera.zoom;
    const {w,h}=containerSize(), paneHeight=paneRectForPreset(down.pane,w,h).height;
    if(!(paneHeight>0))return false;
    const hit=display.pickNativeBlockV2(binding.view,binding.blockEdit.readLease,ray,camera,
      [...recordsRef.current.map(r=>r.object),...pickCurvesRef.current],5*unitsPerFrame/paneHeight);
    if(!hit)return false;
    if(hit.pick&&exactUi.current.onExactMarquee){
      const mode=selectionMode({shiftKey:down.shiftKey,ctrlKey:down.selectionCtrlKey},true,down.interactionProfile)??"replace";
      const expanded=display.expandExactGroupSelectionV2(binding,{bodies:[],curves:[],drawingOccurrences:[hit.pick.instanceId]},
        id=>!lockedRef.current.includes(id)&&!exactUi.current.hiddenMeshIds.includes(id),
        id=>!lockedCurveRef.current.includes(id)&&!exactUi.current.hiddenCurveIds.includes(id));
      exactUi.current.onExactMarquee(expanded,mode);
    }else{
      binding.blocked?.();
    }
    groupClicks.record(down.interactionGeneration,hit.pick&&!down.shiftKey&&!down.selectionCtrlKey?{
      view:binding.view,pane:down.pane,cameraKey,at:[e.clientX,e.clientY],pick:hit.pick,
    }:undefined);
    return true;
  };

  const isExactSelected=(kind:"body"|"curve",id:string)=>{
    const single=exactUi.current.exactSelectionV2;
    const marquee=exactUi.current.exactMarqueeSelectionV2;
    if(kind==="body")return single?.bodyId===id||!!marquee?.bodies.some(b=>b.bodyId===id);
    return !!marquee?.curves.some(c=>c.entityId===id);
  };
  const sketchupContextHit=(e:PointerEvent,down:DownInfo)=>{
    const hit=contextHitAt(e.clientX,e.clientY,down.pane);
    if(hit.kind!=="view")return hit;
    const binding=exactBinding.current,display=kernelDisplayRef.current,pane=panesRef.current.get(down.pane);
    if(!binding||!display||!pane||binding.view!==down.exactViewAtDown||
      (!binding.view.caches.length&&!binding.view.curveCaches?.length&&!binding.view.pointCaches?.length))return hit;
    const ray=modelRayAt(e.clientX,e.clientY,down.pane);
    const {w,h:totalH}=containerSize();
    const h=paneRectForPreset(down.pane,w,totalH).height;
    if(!ray||!(h>0))return hit;
    const {camera,target}=pane;
    const pixelWorld=camera instanceof THREE.OrthographicCamera
      ?(camera.top-camera.bottom)/camera.zoom/h
      :2*camera.position.distanceTo(target)*Math.tan(camera.fov*Math.PI/360)/camera.zoom/h;
    const ordinary=[...recordsRef.current.map(r=>r.object),...pickCurvesRef.current];
    if(binding.view.curveCaches?.length&&binding.curve&&passesSelectionFilter("curve",selectionFilterRef.current)){
      const curveHit=display.pickExactCurveV2(binding.view,binding.curve.readLease,ray,camera,ordinary,true,8*pixelWorld,{px:8,paneHeight:h});
      if(curveHit?.pick){
        const id=curveHit.pick.entityId;
        if(lockedCurveRef.current.includes(id)||exactUi.current.hiddenCurveIds.includes(id))return {kind:"blocked" as const};
        if(!isExactSelected("curve",id))pickOwnedGeometry(e,down,"body");
        return {kind:"exact" as const};
      }
    }
    if(binding.view.caches.length&&passesSelectionFilter("surface",selectionFilterRef.current)){
      const bodyHit=display.pickV2(binding,ray,camera,ordinary,true,0);
      if(bodyHit?.pick){
        const id=bodyHit.pick.bodyId;
        if(lockedRef.current.includes(id)||exactUi.current.hiddenMeshIds.includes(id))return {kind:"blocked" as const};
        if(!isExactSelected("body",id))pickOwnedGeometry(e,down,"body");
        return {kind:"exact" as const};
      }
      if(bodyHit)return {kind:"blocked" as const};
    }
    return hit;
  };
  const endPointer = (e: PointerEvent, cancelled: boolean) => {
    const dolly = ctrlDollyRef.current;
    const wasCtrlDolly = dolly !== null && (dolly.pointerId === undefined || dolly.pointerId === e.pointerId) && (cancelled || e.button === 2);
    if (wasCtrlDolly) ctrlDollyRef.current = null;
    if(!pointerOwner.end("canvas",e.pointerId)) {
      if (wasCtrlDolly) updateControlsEnabled();
      return;
    }
    let down = downInfoRef.current;
    downInfoRef.current = null;
    setMarquee(null);
    if (cancelled) finishGripDrag();
    updateControlsEnabled();
    if (cancelled) paintClicks.cancel();
    if (!down || cancelled || !isCurrentViewportGesture(down.interactionGeneration)) return;

    const dist = Math.hypot(e.clientX - down.startX, e.clientY - down.startY);
    const cb = callbacksRef.current;

    if (down.button === 2) {
      const activeSession = sessionRef.current;
      if (down.startedOnGumballRight && !down.navigationDragged && !down.navigationModified && dist < 4 &&
          down.sessionAtDown === activeSession && !activeSession &&
          !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey) {
        onOpenGumballMenu?.({ x: e.clientX, y: e.clientY });
        return;
      }
      const action = viewportRightAction(down, e, dist, down.sessionAtDown === activeSession);
      if (action === "menu" && !activeSession) {
        const sketchup = down.interactionProfile === "sketchup";
        const invoker = rendererRef.current?.domElement;
        cb.onOpenViewportMenu?.({
          x: e.clientX, y: e.clientY,
          focusInvoker: sketchup && invoker ? () => {
            if (invoker.isConnected && wrap.contains(invoker)) invoker.focus({preventScroll:true});
          } : undefined,
        }, sketchup ? sketchupContextHit(e, down) : undefined);
      } else if (action === "command") {
        if (!activeSession) cb.onRepeatLastCommand?.();
        else if (activeSession.canFinishWithEnter) cb.onInteractiveFinish?.();
        else cb.onInteractiveCancel?.();
      } else if (action === "refresh") refreshAfterNavigation(e);
      return;
    }
    if (down.button === 1) {
      if (down.navigationDragged || dist >= 4) refreshAfterNavigation(e);
      else if (e.button === 1 && opensMiddlePopup(down.interactionProfile) && down.sessionAtDown === sessionRef.current)
        cb.onOpenMmbPopup?.({ x: e.clientX, y: e.clientY });
      return;
    }
    if (down.button !== 0) return;

    // This mode never falls through to normal object/subobject selection.
    const protectedPick=sessionRef.current?.protectedObjectPick;
    if(protectedPick||down.sessionAtDown?.protectedObjectPick){
      const view=panesRef.current.get(down.pane),preview=previewGroupRef.current;
      if(!protectedPick?.current()||dist>=5||!view||!preview||down.sessionAtDown!==sessionRef.current||
          e.altKey||e.target!==rendererRef.current?.domElement||
          paneAtClient(e.clientX,e.clientY)!==down.pane)return;
      const ray=modelRayAt(e.clientX,e.clientY,down.pane);
      if(!ray)return;
      const rect=wrap.getBoundingClientRect();
      const camera=view.camera,paneHeight=paneRectForPreset(down.pane,rect.width,rect.height).height;
      if(paneHeight<=0)return;
      const scale=camera instanceof THREE.OrthographicCamera?(camera.top-camera.bottom)/camera.zoom:
        2*camera.position.distanceTo(view.target)*Math.tan(camera.fov*Math.PI/360)/camera.zoom;
      const hit=protectedObjectRay(ray,preview,protectedPick.marker,5*scale/paneHeight);
      protectedPick.accept(hit,down.selectionCtrlKey?"remove":down.shiftKey?"add":"replace");
      return;
    }

    /* PointsOn drag ended: finish cleanly, no pick/select side effects. */
    if (down.startedOnGrip) {
      finishGripDrag();
      return;
    }

    // SketchUp keyboard tools can take ownership without moving focus away
    // from the canvas. The previous tool must not use this press's release.
    if (down.interactionProfile === "sketchup" && down.sessionAtDown !== sessionRef.current) {
      // A previous stroke can publish between press and release. Re-pick
      // against the new step only within the same continuous pencil run.
      const current=sessionRef.current;
      if (!current?.exactPencilDrag || !current.viewportPointFrame ||
          down.sessionAtDown?.viewportPointFrame !== current.viewportPointFrame) return;
      down={...down,sessionAtDown:current};
    }

    const batchSelect=exactBatchPostSelectV2(sessionRef.current),batchThen=exactBatchPostSelectV2(down.sessionAtDown);
    const componentSelect=sessionRef.current?.exactComponentPostSelect,componentThen=down.sessionAtDown?.exactComponentPostSelect;
    if((batchSelect||batchThen||componentSelect||componentThen)&&sessionRef.current!==down.sessionAtDown)return;

    if (down.interactive) {
      // A frame-free first exact point (Box/Contour) still belongs to the
      // command that received pointerdown, not a replacement command.
      if ((down.sessionAtDown?.exactDocumentPoint||sessionRef.current?.exactDocumentPoint) &&
          down.sessionAtDown!==sessionRef.current) return;
      /* Interactive LMB click: snapped 3D point pick (no marquee / object select). */
      const pencilDrag=dist>=5&&down.interactionProfile==="sketchup"&&down.sessionAtDown===sessionRef.current
        ? sessionRef.current?.exactPencilDrag : undefined;
      const dragToPick =
        down.sessionAtDown === sessionRef.current &&
        !!sessionRef.current?.exactCurveConstruction?.dragToPick;
      const chamferOrFillet = !!(sessionRef.current?.chamferPick || sessionRef.current?.filletPick);
      const maxInteractiveSlip = chamferOrFillet ? 12 : 32;
      if (dist < maxInteractiveSlip || pencilDrag || dragToPick) {
        const useStart = !pencilDrag && !dragToPick && dist >= 5;
        const pickX = useStart ? down.startX : e.clientX;
        const pickY = useStart ? down.startY : e.clientY;
        if(down.packedProofAtDown){
          const old=down.packedProofAtDown,live=packedProofRead.current?.();
          if(!live||old.session!==live.session||old.geometryRevision!==live.geometryRevision||
              old.visibility!==live.visibility||old.visibilityRevision!==live.visibilityRevision||
              down.sessionAtDown!==sessionRef.current)return;
        }
        if (sessionRef.current?.chamferPick || sessionRef.current?.filletPick) {
          // A construction-plane snap cannot identify the retained ray of a crossing line.
          const hit = pickMeshAndCurveAt(pickX,pickY,down.pane);
          if (hit.curveId && hit.curvePoint && hit.curveDistance<=hit.meshDistance) {
            cb.onViewportPickPoint?.(hit.curvePoint.toArray(),null,hit.curveId);
          }
          return;
        }
        if (down.facePlane !== sessionRef.current?.facePlane) return;
        const cachedPick = lastHoverPickRef.current;
        const currentPointSession=sessionRef.current, pointFrame=currentPointSession?.viewportPointFrame;
        if(paneAtClient(pickX,pickY)!==down.pane)return;
        const expectedPlane=pointFrame?.basePlane??pointFrame?.plane;
        if((pointFrame||down.sessionAtDown?.viewportPointFrame)&&(!pointFrame||down.sessionAtDown!==currentPointSession||paneAtClient(pickX,pickY)!==down.pane||cplaneRef.current!==expectedPlane||(!pointFrame.anyPane&&(down.pane!==pointFrame.preset||layoutRef.current!=="single"))))return;
        if((currentPointSession?.exactCurveConstruction?.finish||down.sessionAtDown?.exactCurveConstruction?.finish)&&down.sessionAtDown!==currentPointSession)return;
        const drawingPlane = pointFrame?.plane ?? currentPointSession?.centerArcPlane ?? currentPointSession?.rectanglePlane;
        if ((drawingPlane || down.sessionAtDown?.centerArcPlane || down.sessionAtDown?.rectanglePlane) &&
            down.sessionAtDown !== sessionRef.current) return;
        const componentPick = sessionRef.current?.commandName==="ComponentInsert" ||
          down.sessionAtDown?.commandName==="ComponentInsert";
        if(componentPick&&down.sessionAtDown!==sessionRef.current)return;
        if (axisLock.current && down.sessionAtDown !== axisLock.current.session) return;
        const surfacePick = sessionRef.current?.pickConstraint.kind === "surface-distance" ||
          down.sessionAtDown?.pickConstraint.kind === "surface-distance";
        if (surfacePick && down.sessionAtDown !== sessionRef.current) return;
        const pencilClick = down.interactionProfile === "sketchup" && sessionRef.current?.commandName === "Line";
        const direction=activeRhinoDirection(down.pane);
        const canReusePick = !direction && !surfacePick && !componentPick && !drawingPlane && !axisLock.current && !down.facePlane &&
          !pencilClick && !packedProofScope.current.enabled &&
          cachedPick !== null &&
          cachedPick.session === sessionRef.current &&
          cachedPick.aids === aidsRef.current &&
          cachedPick.documentRevision===(referenceInputs.current.documentRevision??0) &&
          (cachedPick.osnapSuspended===true)===osnapSuspended() &&
          cachedPick.cplane === cplaneRef.current &&
          cachedPick.pane === down.pane &&
          cachedPick.cameraKey === pickCameraKey(down.pane) &&
          cachedPick.shiftKey === e.shiftKey &&
          cachedPick.stepIndex === (sessionRef.current?.stepIndex ?? -1) &&
          Math.hypot(pickX - cachedPick.clientX, pickY - cachedPick.clientY) <= 5;
        const constrain=direction?undefined:currentPointSession?.exactCurveConstruction?.constrainPoint;
        const computed =
          canReusePick && cachedPick
            ? { point: cachedPick.point, snap: cachedPick.snap }
            : computeInteractivePoint(pickX, pickY, down.pane, constrain?false:e.shiftKey, pencilClick,true);
        if(computed&&constrain&&!canReusePick)computed.point=constrain(computed.point,e.shiftKey);
        if(pencilDrag){
          const origin=currentPointSession?.pickedPoints[0]??computeInteractivePoint(down.startX,down.startY,down.pane,false)?.point;
          if(origin&&computed)void pencilDrag(origin,computed.point);
          return;
        }
        const rimLookup=currentPointSession?.exactPencilReset?undefined:sketchPullRef.current?.rectangleRim;
        if(pencilClick && rimLookup && !axisLock.current && !e.shiftKey && down.pane==="perspective" &&
           layoutRef.current==="single" && !pencilReferenceClipped() && aidsRef.current.osnap) {
          const camera=panesRef.current.get("perspective")?.camera;
          const frame=wrap.getBoundingClientRect();
          const rim=camera instanceof THREE.PerspectiveCamera ? pickRectanglePencilRim({camera,frame,
            probe:frontRectangleRegionAt,rim:rimLookup,
            competingCurve:p=>curveCoversRectangleRim(p,camera,frame.width,frame.height)},pickX,pickY,computed?.snap??null) : undefined;
          const axis=computed?.pencilAxis,points=sessionRef.current?.pickedPoints,first=points?.[points.length-1];
          if(rim&&(axis===undefined||!first||validAxisPreview(first,rim.point,axis))) {
            const snap:SnapHit={point:rim.point,kind:"Near",pencilRim:rim};
            setHoverSnap(snap);
            setHoverScreen({x:pickX-frame.left,y:pickY-frame.top});
            cb.onViewportPickPoint?.(rim.point,snap);
            return;
          }
        }
        if (computed) {
          const lock = axisLock.current;
          const axis = lock?.axis ?? computed.pencilAxis;
          const points = (lock?.session ?? sessionRef.current)?.pickedPoints;
          if (axis !== undefined && points?.length &&
              !validAxisPreview(points[points.length - 1]!, computed.point, axis)) return;
          const rect = wrap.getBoundingClientRect();
          const inElevator = !!activeRhinoElevator(down.pane);
          const momentaryLine = down.interactionProfile==="rhino" && currentPointSession?.commandName==="Line" &&
            currentPointSession.pickedPoints.length===1 && !currentPointSession.sketchPencil;
          if (!inElevator && !momentaryLine && (e.ctrlKey || e.metaKey || down.ctrlKey || down.selectionCtrlKey) && !e.altKey && !e.shiftKey &&
              beginRhinoElevator(down.pane, computed.point)) {
            onElevatorBegin?.(down.pane);
            setHoverScreen({ x: pickX - rect.left, y: pickY - rect.top });
            setHoverSnap(computed.snap);
            cacheHoverPick(computed, pickX, pickY, down.pane, false);
            return;
          }
          if (inElevator) clearRhinoElevator();
          setHoverScreen({ x: pickX - rect.left, y: pickY - rect.top });
          setHoverSnap(computed.snap);
          cacheHoverPick(computed, pickX, pickY, down.pane,e.shiftKey);
          const snap=computed.snap;
          // Planar/other constraints can deliberately project the selected
          // point elsewhere; that no longer authorizes a topological split.
          const receiptMatches=snap?.pencilEdge?.point.every((n,i)=>n===computed.point[i]);
          cb.onViewportPickPoint?.(computed.point,snap?.pencilEdge && !receiptMatches
            ? {...snap,pencilEdge:undefined} : snap,undefined,currentPointSession?{session:currentPointSession,frame:pointFrame,generation:down.interactionGeneration,pane:down.pane}:undefined);
        }
      }
      return;
    }
    if (down.startedOnGumball) return;

    if(down.appearancePaint){
      const action=down.appearancePaint,binding=exactBinding.current,pane=panesRef.current.get(down.pane),display=kernelDisplayRef.current;
      const current=()=>callbacksRef.current.onPaintNativeAppearance===action&&
        exactBinding.current?.view.documentId===down.exactViewAtDown?.documentId&&
        !sessionRef.current&&isCurrentViewportGesture(down.interactionGeneration);
      if(!current()||down.appearanceCameraKey!==pickCameraKey(down.pane)||binding?.view!==down.exactViewAtDown||!binding||!pane||!display||e.target!==rendererRef.current?.domElement||
          paneAtClient(e.clientX,e.clientY)!==down.pane||e.altKey||e.ctrlKey||e.metaKey||e.shiftKey)return;
      const blocked=new Set([...exactUi.current.hiddenMeshIds,...lockedRef.current]);
      if(dist>=5){
        paintClicks.flush();
        const rect=wrap.getBoundingClientRect(),{w,h}=containerSize();
        const faces=display.computeExactSubMarquee(binding,{startX:down.relX,startY:down.relY,
          curX:e.clientX-rect.left,curY:e.clientY-rect.top},pane.camera,paneRectForPreset(down.pane,w,h),
          id=>!blocked.has(id)).filter(p=>p.kind==="face");
        if(faces.length)action(faces,false);
      }else{
        const ray=modelRayAt(e.clientX,e.clientY,down.pane);
        if(!ray)return;
        const hit=display.pickV2(binding,ray,pane.camera,[...recordsRef.current.map(r=>r.object),...pickCurvesRef.current],true,0);
        if(hit?.pick?.kind==="face"&&!blocked.has(hit.pick.bodyId))
          paintClicks.click(hit.pick,[e.clientX,e.clientY],action,()=>current()&&
            !lockedRef.current.includes(hit.pick!.bodyId)&&!exactUi.current.hiddenMeshIds.includes(hit.pick!.bodyId));
      }
      return;
    }
    if (down.appearanceSample) {
      if (dist < 5 && cb.onSampleMeshAppearance === down.appearanceSample) {
        const binding=exactBinding.current,pane=panesRef.current.get(down.pane);
        const ray=modelRayAt(e.clientX,e.clientY,down.pane);
        if(binding&&pane&&ray&&binding.view===down.exactViewAtDown){
          const hit=kernelDisplayRef.current?.pickV2(binding,ray,pane.camera,
            [...recordsRef.current.map(r=>r.object),...pickCurvesRef.current],true,0);
          if(hit){
            if(hit.pick?.kind==="face"&&!lockedRef.current.includes(hit.pick.bodyId))
              down.appearanceSample(hit.pick.bodyId,hit.pick);
            return;
          }
        }
        const pick=contextHitAt(e.clientX,e.clientY,down.pane,true);
        down.appearanceSample(pick.kind==="picked"&&pick.type==="mesh"?pick.id:null);
      }
      return;
    }

    // A native batch's postselection is exclusive. A pointer begun in a
    // retired selection step must not become a point pick in the next step.
    if(batchSelect||batchThen){
      if(!batchSelect?.()||down.ctrlShift||e.altKey||
        exactBinding.current?.view!==down.exactViewAtDown)return;
      if(!down.marquee){
        if(dist<5)pickOwnedGeometry(e,down,"body");
        return;
      }
    }

    // A command-scoped target cannot turn into a whole-body or point click
    // when the command ends or changes between press and release.
    const exclusive=exclusiveComponentPick(exactBinding.current);
    if(down.exactComponentAtDown||exclusive){
      if(!exclusive||down.exactComponentAtDown!==exactBinding.current)return;
      if(!down.marquee){kernelDisplayRef.current?.setComponentHoverV2();if(dist<6)pickOwnedGeometry(e,down,"subObject");return;}
    }
    const selectionKeys = {shiftKey:down.shiftKey,ctrlKey:down.selectionCtrlKey};

    /* Ctrl+Shift+Left-Click: Rhino sub-object face selection (exact shortcut). */
    if (((down as DownInfo).ctrlShift || nativeSubDRef.current.postSelect) && !down.marquee && dist < (down.ctrlShift ? 6 : 5)) {
      if(pickOwnedGeometry(e,down,"subObject"))return;
      if(exactBinding.current?.componentPicking)return;
      const sub = pickSubObjectAt(e.clientX, e.clientY, down.pane);
      if (!sub && down.edgeRecords === recordsRef.current && cb.onSelectComponentEdges &&
          !sessionRef.current && !nativeSubDRef.current.postSelect && nativeSubDRef.current.mode === "edge") {
        const target = singlePhysicalEdge(e.clientX, e.clientY, down.pane, wrap);
        if (target) cb.onSelectComponentEdges([target], []);
        return;
      }
      cb.onSelectSubObject?.(sub, e.altKey, e.ctrlKey || e.metaKey);
      return;
    }

    if (!down.marquee && dist < 5) {
      if (!sessionRef.current && !selectionKeys.shiftKey && !selectionKeys.ctrlKey) {
        const aux = pickLightOrAnnotationAt(e.clientX, e.clientY, down.pane);
        if (aux.dotOverlay && aux.annotationId) {
          groupClicks.record(down.interactionGeneration);
          cb.onSelectMeshes?.([], "replace"); cb.onSelectCurves?.([], "replace");
          cb.onSelectLight?.(null); cb.onSelectAnnotation?.(aux.annotationId);
          return;
        }
        if (aux.lightId) {
          groupClicks.record(down.interactionGeneration);
          cb.onSelectMeshes?.([], "replace"); cb.onSelectCurves?.([], "replace");
          cb.onSelectAnnotation?.(null); cb.onSelectLight?.(aux.lightId);
          return;
        }
        if (aux.annotationId) {
          groupClicks.record(down.interactionGeneration);
          cb.onSelectMeshes?.([], "replace"); cb.onSelectCurves?.([], "replace");
          cb.onSelectLight?.(null); cb.onSelectAnnotation?.(aux.annotationId);
          return;
        }
      }
      if(!sessionRef.current&&pickBlockClick(e,down)){
        if(!selectionKeys.shiftKey&&!selectionKeys.ctrlKey){cb.onSelectLight?.(null);cb.onSelectAnnotation?.(null);}
        return;
      }
      if(pickOwnedGeometry(e,down,"body")){
        if(!sessionRef.current){
          if(!selectionKeys.shiftKey&&!selectionKeys.ctrlKey){
            cb.onSelectLight?.(null);cb.onSelectAnnotation?.(null);
            groupClicks.record(down.interactionGeneration);
          }else groupClicks.retire();
        }
        return;
      }
      const preview = cb.blueprintPreviewPick;
      if (preview?.ids.size && !sessionRef.current && !down.sessionAtDown && !e.altKey &&
          !selectionKeys.shiftKey && !selectionKeys.ctrlKey && down.pickReuse?.cameraKey === pickCameraKey(down.pane)) {
        const hit = contextHitAt(e.clientX, e.clientY, down.pane, true, preview.ids);
        if (hit.kind === "picked") { preview.pick(hit.id); return; }
      }
      if(!sessionRef.current){
        if(!selectionKeys.shiftKey&&!selectionKeys.ctrlKey)
          groupClicks.record(down.interactionGeneration);
        else groupClicks.retire();
      }
      /* Left click pick: meshes AND curves; a closer curve hit wins.
         Reuse the pointerdown pick only for a stationary click at the
         exact same pixel with camera/records/locks/filter unchanged;
         any doubt falls back to a fresh raycast at the up position. */
      const reuse = down.pickReuse;
      const canReuseDownPick =
        !!reuse &&
        e.clientX === down.startX &&
        e.clientY === down.startY &&
        reuse.records === recordsRef.current &&
        reuse.pickCurves === pickCurvesRef.current &&
        reuse.locked === lockedRef.current &&
        reuse.lockedCurves === lockedCurveRef.current &&
        reuse.filter === selectionFilterRef.current &&
        reuse.renderToken === renderTokenRef.current &&
        reuse.cameraKey === pickCameraKey(down.pane);
      const pickedBoth = canReuseDownPick
        ? {
            meshId: down.startedOnMeshId,
            curveId: down.startedOnCurveId,
            meshDistance: down.pickedMeshDistance ?? Infinity,
            curveDistance: down.pickedCurveDistance ?? Infinity,
          }
        : pickMeshAndCurveAt(e.clientX, e.clientY, down.pane);
      const hitMeshOrCurve = !!(pickedBoth.meshId || pickedBoth.curveId);
      const mode = selectionMode(selectionKeys, hitMeshOrCurve,down.interactionProfile);
      if (!mode) return; // a modified miss must not clear the rest of the selection
      if (hitMeshOrCurve) {
        cb.onSelectLight?.(null);
        cb.onSelectAnnotation?.(null);
      }
      // SketchUp Select replaces the whole ordinary selection, not just
      // the clicked geometry type. Mixed groups already own both channels.
      const replaceWhole = down.interactionProfile === "sketchup" && mode === "replace" &&
        !down.sessionAtDown && !sessionRef.current;
      if (
        pickedBoth.curveId &&
        (!pickedBoth.meshId || pickedBoth.curveDistance <= pickedBoth.meshDistance)
      ) {
        if (!cb.onPickMixedGroup?.(pickedBoth.curveId, mode)) {
          if (replaceWhole) cb.onSelectMeshes?.([], "replace");
          cb.onSelectCurves?.([pickedBoth.curveId], mode);
        }
      } else if (pickedBoth.meshId) {
        if (!cb.onPickMixedGroup?.(pickedBoth.meshId, mode)) {
          if (replaceWhole) cb.onSelectCurves?.([], "replace");
          cb.onSelectMeshes?.([pickedBoth.meshId], mode);
        }
      } else {
        /* Wave P-4H2: no mesh/curve hit -> try light / annotation gizmos. */
        const aux = pickLightOrAnnotationAt(e.clientX, e.clientY, down.pane);
        if (aux.lightId) {
          cb.onSelectMeshes?.([], "replace");
          cb.onSelectCurves?.([], "replace");
          cb.onSelectAnnotation?.(null);
          cb.onSelectLight?.(aux.lightId);
        } else if (aux.annotationId) {
          cb.onSelectMeshes?.([], "replace");
          cb.onSelectCurves?.([], "replace");
          cb.onSelectLight?.(null);
          cb.onSelectAnnotation?.(aux.annotationId);
        } else {
          cb.onSelectMeshes?.([], "replace");
          cb.onSelectCurves?.([], "replace");
          cb.onSelectLight?.(null);
          cb.onSelectAnnotation?.(null);
        }
      }
      return;
    }

    publishMarqueeSelection(down,e,{
      rect:()=>wrap.getBoundingClientRect(),currentEdgeRecords:recordsRef.current,exactOnly:!!batchSelect,
      componentEligible:!sessionRef.current&&!nativeSubDRef.current.postSelect&&
        nativeSubDRef.current.mode!=="face"&&nativeSubDRef.current.mode!=="vertex",
      exactComponents:(area,preset)=>{
        const binding=exactBinding.current,pane=panesRef.current.get(preset),display=kernelDisplayRef.current;
        if(!down.exactComponentDrag||!binding?.pickedComponents||binding.view!==down.exactViewAtDown||
            !pane||!display||sessionRef.current||nativeSubDRef.current.postSelect||
            (!exclusiveComponentPick(binding)&&!passesSelectionFilter("subObject",selectionFilterRef.current)))return;
        const {w,h}=containerSize(), blocked=new Set([...exactUi.current.hiddenMeshIds,...lockedRef.current]);
        const hits=display.computeExactSubMarquee(binding,area,pane.camera,paneRectForPreset(preset,w,h),id=>!blocked.has(id));
        if(binding.componentPicking){
          const components=hits.filter(hit=>hit.kind===binding.componentPicking);
          if(components.length)binding.pickedComponents(components,down.selectionCtrlKey&&!down.shiftKey?"remove":"add");
          else if(Math.hypot(e.clientX-down.startX,e.clientY-down.startY)<16)pickOwnedGeometry(e,down,"subObject");
          return true;
        }
        if(hits.length){binding.pickedComponents(hits);return true;}
        if(Math.hypot(e.clientX-down.startX,e.clientY-down.startY)<16&&pickOwnedGeometry(e,down,"subObject"))return true;
      },
      pickComponentEdges, computeMarqueeSelection, computeMarqueeCurveSelection,
      computeExactMarqueeSelection:(area,preset)=>{
        const binding=exactBinding.current,pane=panesRef.current.get(preset),display=kernelDisplayRef.current;
        if(!binding||binding.view!==down.exactViewAtDown||!pane||!display)return {bodies:[],curves:[]};
        const {w,h}=containerSize(),filter=selectionFilterRef.current;
        const bodyBlocked=new Set([...exactUi.current.hiddenMeshIds,...lockedRef.current]);
        const curveBlocked=new Set([...exactUi.current.hiddenCurveIds,...lockedCurveRef.current]);
        return display.computeExactMarqueeSelection(binding,area,pane.camera,paneRectForPreset(preset,w,h),
          id=>passesSelectionFilter("surface",filter)&&!bodyBlocked.has(id),id=>passesSelectionFilter("curve",filter)&&!curveBlocked.has(id),
          id=>passesSelectionFilter("point",filter)&&!curveBlocked.has(id),
          down.interactionProfile==="sketchup"?(down.selectionCtrlKey&&down.shiftKey):(down.selectionCtrlKey&&!down.shiftKey));
      },
      onExactMarquee:exactUi.current.onExactMarquee,
      onEdges:cb.onSelectComponentEdges,onMeshes:cb.onSelectMeshes,onCurves:cb.onSelectCurves,
      computeAssetMarqueeSelection:host.computeAssetMarqueeSelection,onAssets:host.onAssetMarquee,
    });
  };

  const onUp = (e: PointerEvent) => endPointer(e, false);
  const onCancel = (e: PointerEvent) => endPointer(e, true);
  return {
    onUp, onCancel, cancelPaint:paintClicks.cancel,
  };
}
