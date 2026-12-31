import {nextPencilReference} from "./exactPencilReferenceV2";
import type { RhinoDirectionSample } from "./rhinoPointModifiers";
import { axisForKey, wantsSketchInferenceShift, wantsSketchReferenceKey, canLockAxis, type WorldAxis } from "./sketchAxis";
import { pointOnPencilReference } from "./sketchPencilReference";
import type { CameraPreset, InteractiveSessionState } from "../types/blueprint";
import type { PointerFlowHost } from "./viewportPointerPorts";

export function createPointerHover(
  host: Pick<PointerFlowHost,
    "pencilDonors" | "sessionRef" | "downInfoRef" | "paneAtClient" | "referenceScope" | "isSketchPencilSession" |
    "axisLock" | "referenceInputs" | "pencilReferenceClipped" | "pointerOwner" | "modelRayAt" |
    "referencePointer" | "curveRecordsRef" | "livePencilEdge" | "recordsRef" | "pencilReference" |
    "clearPickMarker" | "smartTrack" | "activePaneRef" | "setHoverSnap" | "callbacksRef" | "rendererRef" |
    "interactionProfileRef" | "computeInteractivePoint" | "setReferenceCue" | "aidsRef" |
    "setAxisEndOn" | "setInferredAxis" | "setAxisCue" | "setHoverScreen" | "cacheHoverPick" |
    "hoverGripMeshRef" | "refreshGripColors" | "toggleRhinoDirection" | "activeRhinoDirection" | "recordRhinoDirectionSample" |
    "setRhinoAlt" | "clearRhinoDirection" | "lastHoverPickRef"
  >, wrap: HTMLDivElement,
) {
  const {
    pencilDonors, sessionRef, downInfoRef, paneAtClient, referenceScope, isSketchPencilSession, axisLock,
    referenceInputs, pencilReferenceClipped, pointerOwner, modelRayAt, referencePointer,
    curveRecordsRef, livePencilEdge, recordsRef, pencilReference, clearPickMarker, smartTrack,
    activePaneRef, setHoverSnap, callbacksRef, rendererRef, interactionProfileRef,
    computeInteractivePoint, setReferenceCue, aidsRef, setAxisEndOn, setInferredAxis, setAxisCue,
    setHoverScreen, cacheHoverPick, hoverGripMeshRef, refreshGripColors, toggleRhinoDirection,
    activeRhinoDirection, setRhinoAlt, clearRhinoDirection,recordRhinoDirectionSample,lastHoverPickRef,
  } = host;
  let refreshFrame = 0;
  function cancelRefresh() {
    if (refreshFrame) cancelAnimationFrame(refreshFrame);
    refreshFrame = 0;
  }
  // Refresh a stationary pointer once after navigation. This is preview-only:
  // no fake click, and no delayed action after another down, leave or Esc.
  function refreshAfterNavigation(e:MouseEvent) {
    const session=sessionRef.current;
    if (!session || session.options.__selecting==="Yes") return;
    const {clientX,clientY,shiftKey}=e;
    cancelRefresh();
    refreshFrame=requestAnimationFrame(()=>{
      refreshFrame = 0;
      if (downInfoRef.current || sessionRef.current!==session) return;
      const preset=paneAtClient(clientX,clientY);
      if (preset) hoverAt(clientX,clientY,preset,shiftKey,wrap.getBoundingClientRect());
    });
  }
  let axisCursor: { x: number; y: number; shift:boolean } | null = null;
  let rhinoSample:RhinoDirectionSample|undefined;
  let pencilDwell: number | undefined;
  const clearPencilDwell = () => window.clearTimeout(pencilDwell);
  function schedulePencilReference(clientX:number,clientY:number,preset:CameraPreset) {
    clearPencilDwell();
    const session=sessionRef.current;
    const scope=session && referenceScope(session,preset);
    if (!scope || !session || !isSketchPencilSession(session) || axisLock.current ||
        (!session.exactPencilReset && !referenceInputs.current.standaloneScene) || pencilReferenceClipped()) return;
    pencilDwell=window.setTimeout(() => {
      if (session!==sessionRef.current || scope.revision!==(referenceInputs.current.documentRevision??0) ||
          !axisCursor || axisCursor.x!==clientX || axisCursor.y!==clientY || paneAtClient(clientX,clientY)!==preset ||
          axisLock.current || downInfoRef.current || pointerOwner.mode!=="idle" || pencilReferenceClipped()) return;
      if(session.exactPencilReset){
        const rows=pencilDonors(clientX,clientY,preset);
        const donor=rows[0];
        if(!donor)return;
        pencilReference.current={...donor,pane:preset,session};
        hoverAt(clientX,clientY,preset,false,wrap.getBoundingClientRect(),false);
        return;
      }
      const ray=modelRayAt(clientX,clientY,preset);
      const pointer=referencePointer(clientX,clientY,preset);
      if (!ray || !pointer || pointer.camera!==scope.view) return;
      // An exact pane-pixel confirmation narrows Three's broader line-ray threshold.
      // Include locked curves/occluding meshes, avoiding a hit-through to another Line.
      const close=ray.intersectObjects(curveRecordsRef.current.map(c=>c.object).filter(o=>o.visible),false)
        .filter(({point,distance})=>{
          const p=point.clone().project(pointer.camera);
          return Number.isFinite(distance) && p.z>=-1 && p.z<=1 &&
            Math.hypot((p.x-pointer.cursor.x)*pointer.size.width/2,(p.y-pointer.cursor.y)*pointer.size.height/2)<=6;
        });
      if (!close.length) return; // blank movement does not revoke an acquired reference
      const candidate=close[0]!;
      const id=candidate.object.userData.curveId as string|undefined;
      const renderIndex: unknown = candidate.object.userData.curveIndex;
      const edge=close.length===1 && id && typeof renderIndex === "number"
        ? livePencilEdge(id,undefined,renderIndex) : null;
      const solids=recordsRef.current.map(r=>r.object).filter(o=>o.visible);
      const occluder=ray.intersectObjects(solids,false)[0];
      pencilReference.current=edge && id && (!occluder || occluder.distance>candidate.distance+1e-6)
        ? {edge,id,pane:preset,session} : null;
      hoverAt(clientX,clientY,preset,false,wrap.getBoundingClientRect(),false);
    },180);
  }
  function refreshAxisCursor(session: InteractiveSessionState, refresh = true) {
    const cursor = axisCursor;
    clearPickMarker();
    smartTrack.clearTracking(activePaneRef.current);
    setHoverSnap(null);
    const pane = cursor && paneAtClient(cursor.x, cursor.y);
    if (refresh && cursor && pane) hoverAt(cursor.x, cursor.y, pane, false, wrap.getBoundingClientRect());
    else callbacksRef.current.onViewportHoverPoint?.(session.pickedPoints[session.pickedPoints.length - 1]!, null);
  }
  const onAxisKey = (e: KeyboardEvent) => {
    const axis = axisForKey(e), hold = wantsSketchInferenceShift(e), reference = wantsSketchReferenceKey(e);
    const canvas = rendererRef.current?.domElement;
    const session = sessionRef.current;
    if(e.key==="Shift"&&interactionProfileRef.current==="rhino"&&canvas&&document.activeElement===canvas&&session&&axisCursor&&!downInfoRef.current&&pointerOwner.mode==="idle"){
      const pane=paneAtClient(axisCursor.x,axisCursor.y);
      if(pane)hoverAt(axisCursor.x,axisCursor.y,pane,true,wrap.getBoundingClientRect(),false);
      return;
    }
    const cycle=e.key==="Alt"&&!e.repeat&&!e.ctrlKey&&!e.metaKey&&!e.shiftKey&&!e.defaultPrevented&&!e.isComposing;
    if ((axis === null && !hold && !reference && !cycle) || !canvas || e.target !== canvas || document.activeElement !== canvas ||
        interactionProfileRef.current !== "sketchup" || !session || !canLockAxis(session) ||
        downInfoRef.current || pointerOwner.mode !== "idle" ||
        document.querySelector('dialog[open], [aria-modal="true"]:not([hidden])')) return;
    const cursor=axisCursor, preset=cursor && paneAtClient(cursor.x,cursor.y);
    if(cycle){
      if(!session.exactPencilReset||!cursor||!preset||axisLock.current||pencilReferenceClipped())return;
      const rows=pencilDonors(cursor.x,cursor.y,preset);
      const donor=nextPencilReference(rows,pencilReference.current?.edge.source);
      if(!donor)return;
      e.preventDefault();e.stopPropagation();clearPencilDwell();
      pencilReference.current={...donor,pane:preset,session};
      hoverAt(cursor.x,cursor.y,preset,false,wrap.getBoundingClientRect(),false);
      return;
    }
    const current=(hold || reference) && isSketchPencilSession(session) && !axisLock.current && cursor && preset
      ? computeInteractivePoint(cursor.x,cursor.y,preset,false) : null;
    if (reference || (hold && current?.pencilReference)) {
      if (!isSketchPencilSession(session)) return;
      if (axisLock.current?.source === "reference" && reference && !axisLock.current.hold) {
        axisLock.current=null;
        setReferenceCue(null);
      } else {
        const relation = current?.pencilReference;
        const donor = pencilReference.current;
        if (!relation || !donor || !preset || axisLock.current) return;
        const scope=referenceScope(session,preset);
        if (!scope) return;
        const isCurrent=() => sessionRef.current===session && pencilReference.current===donor &&
          !!livePencilEdge(donor.id,donor.edge.source) && referenceScope(session,preset)?.view===scope.view &&
          (referenceInputs.current.documentRevision??0)===scope.revision;
        axisLock.current={session,source:"reference",direction:relation.direction,hold,isCurrent,
          resolve:(x,y,pane) => {
            const pointer=pane===preset && isCurrent() && referencePointer(x,y,preset);
            const edge=pointer && livePencilEdge(donor.id,donor.edge.source);
            return pointer && edge ? pointOnPencilReference(relation,edge,scope,pointer,
              aidsRef.current.gridSnap ? aidsRef.current.gridSnapStep : 0)?.point ?? null : null;
          }};
        setReferenceCue({kind:relation.kind,locked:true});
      }
      e.preventDefault();
      e.stopPropagation();
      setAxisEndOn(false);
      setInferredAxis(null);
      refreshAxisCursor(session);
      return;
    }
    let next: WorldAxis | null;
    if (hold) {
      const cursor = axisCursor;
      const pane = cursor && paneAtClient(cursor.x,cursor.y);
      if (!isSketchPencilSession(session) || axisLock.current || !cursor || !pane) return;
      const current = computeInteractivePoint(cursor.x,cursor.y,pane,false)?.pencilAxis;
      if (current === undefined) return;
      next = current;
    } else {
      next = axisLock.current?.axis === axis ? null : axis;
    }
    e.preventDefault();
    e.stopPropagation();
    axisLock.current = next === null ? null : {session,axis:next,source:hold ? "shift" : "arrow"};
    setAxisCue(next);
    setReferenceCue(null);
    setInferredAxis(null);
    setAxisEndOn(false);
    refreshAxisCursor(session);
  };
  function releasePencilShift(refresh: boolean) {
    const lock = axisLock.current;
    if (lock?.source !== "shift" && !(lock?.source === "reference" && lock.hold)) return;
    axisLock.current = null;
    setReferenceCue(null);
    setAxisCue(null);
    setInferredAxis(null);
    setAxisEndOn(false);
    if (sessionRef.current === lock.session) refreshAxisCursor(lock.session,refresh);
  }
  const onAxisKeyUp = (e: KeyboardEvent) => {
    if (e.key === "Shift" && !e.shiftKey) {
      if(interactionProfileRef.current==="rhino"&&axisCursor){axisCursor.shift=false;refreshRhinoPoint();}
      else releasePencilShift(!downInfoRef.current);
    }
  };
  function refreshRhinoPoint() {
    const cursor=axisCursor, pane=cursor&&paneAtClient(cursor.x,cursor.y);
    if(!cursor||!pane||downInfoRef.current||!sessionRef.current)return;
    hoverAt(cursor.x,cursor.y,pane,cursor.shift,wrap.getBoundingClientRect(),false);
  }
  function claimRhinoDirection(){
    const canvas=rendererRef.current?.domElement, cursor=axisCursor;
    if(!canvas||canvas.ownerDocument.activeElement!==canvas||interactionProfileRef.current!=="rhino"||
        downInfoRef.current||pointerOwner.mode!=="idle"||!cursor)return false;
    const pane=paneAtClient(cursor.x,cursor.y);
    if(!pane||activePaneRef.current!==pane||rhinoSample?.scope.pane!==pane||!toggleRhinoDirection(rhinoSample))return false;
    refreshRhinoPoint();
    return true;
  }
  const onAxisBlur = () => { releasePencilShift(false); onLeave(); };
  // An oriented Box height is meaningful only where the frozen normal can
  // actually be resolved. Retire its ghost on an end-on/no-hit ray or leave.
  // A later explicit signed height may still complete the unchanged base.
  function clearInvalidPointHover() {
    const s=sessionRef.current;
    lastHoverPickRef.current=null;
    s?.exactCurveConstruction?.hoverInvalid?.();
    if(s?.exactBoxPlane&&s.pickConstraint.kind==="surface-distance")
      callbacksRef.current.onViewportHoverPoint?.([...s.pickConstraint.basePoint],null);
  }
  function hoverAt(x:number,y:number,preset:CameraPreset,shift:boolean,rect:DOMRect, acquire=true) {
    axisCursor = { x, y, shift };
    rhinoSample = undefined;
    if (acquire) schedulePencilReference(x,y,preset);
    const constrain=activeRhinoDirection(preset)?undefined:sessionRef.current?.exactCurveConstruction?.constrainPoint;
    const computed=computeInteractivePoint(x,y,preset,constrain?false:shift);
    if(computed&&constrain)computed.point=constrain(computed.point,shift);
    setInferredAxis(computed?.pencilAxis ?? null);
    if (axisLock.current?.source !== "reference") {
      const kind=computed?.pencilReference?.kind;
      setReferenceCue(current=>current?.kind===kind && !current?.locked ? current : kind ? {kind,locked:false} : null);
    }
    if (!computed) {
      clearInvalidPointHover();
      const points = axisLock.current?.session.pickedPoints;
      if (points?.length) callbacksRef.current.onViewportHoverPoint?.(points[points.length - 1]!, null);
      setHoverScreen(null); setHoverSnap(null); clearPickMarker(); return;
    }
    rhinoSample=recordRhinoDirectionSample(preset,x,y,shift);
    cacheHoverPick(computed,x,y,preset,shift);
    setHoverScreen({x:x-rect.left,y:y-rect.top});
    setHoverSnap(computed.snap);
    callbacksRef.current.onViewportHoverPoint?.(computed.point,computed.snap);
  }
  const onLeave = () => {
    clearInvalidPointHover();
    axisCursor = null;
    rhinoSample = undefined;
    setRhinoAlt(false);clearRhinoDirection();
    clearPencilDwell();
    if (axisLock.current?.source !== "reference") setReferenceCue(null);
    setInferredAxis(null);
    cancelRefresh();
    setHoverSnap(null);
    setHoverScreen(null);
    smartTrack.clearTracking(activePaneRef.current);
    clearPickMarker();
    if (hoverGripMeshRef.current) {
      hoverGripMeshRef.current = null;
      refreshGripColors();
    }
  };

  return {
    cancelRefresh, refreshAfterNavigation, clearPencilDwell, hoverAt, onLeave, onAxisKey,
    onAxisKeyUp, onAxisBlur, refreshRhinoPoint, claimRhinoDirection,
  };
}
