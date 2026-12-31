import {bindNativeReviewPointer} from "./nativeTomoAiReviewPicking";
import {createExactControlPointerV2} from "./exactControlGripsV2";
import { installDirectAltCopy } from "./directAltCopy";
import { subscribeViewportInteractionTransition } from "../rhino/interactionPreference";
import { createWorkspaceGroupClickSeries } from "../rhino/workspaceInteractionDraft";
import { useEffect } from "react";
import type { DownInfo, PointerFlowHost } from "./viewportPointerPorts";
import { createPointerPress } from "./viewportPointerPress";
import { createPointerMove } from "./viewportPointerMove";
import { createPointerRelease } from "./viewportPointerRelease";
import { createPointerHover } from "./viewportPointerHover";
import { withPinnedCurvePoint } from "./viewportPinnedCurvePoint";
import type { ViewportElevatorHandle } from "./rhinoPointModifiers";

/** Mount once per canvas; pointer capture and release see the same owner and press receipt. */
export function bindViewportPointerFlow(host: PointerFlowHost, wrap: HTMLDivElement,
  directionControl?:{current:(()=>boolean)|null},
  elevatorControl?:{current:ViewportElevatorHandle|null}) {
  const {
    downInfoRef, pointerOwner, setMarquee, updateControlsEnabled, cancelHandleDrag, cancelFaceDrag,
    canPaintOnlyMarquee, smartTrack, gumballRef, altKeyHeldRef, gumballDraggingRef, latchFaceCopy,
    setGumballCopy, ctrlKeyHeldRef, subObjectDragRef, gumballCopyRef, cancelGumballNumericInput,
    ctrlDollyRef, orbitingRef, finishGripDrag, lastHoverPickRef, setHoverSnap, setHoverScreen,
    clearPickMarker, setRhinoAlt, clearRhinoDirection, clearRhinoElevator, interactionProfileRef, sessionRef, rendererRef, paneAtClient,
  } = host;
  const groupClicks = createWorkspaceGroupClickSeries<import("./viewportPointerPorts").NativeBlockClickV2>();
  const pointHost = withPinnedCurvePoint(host);
  const hover = createPointerHover(pointHost, wrap);
  const { cancelRefresh, clearPencilDwell, onAxisKey, onAxisKeyUp, onAxisBlur, onLeave, refreshRhinoPoint, claimRhinoDirection } = hover;
  if(directionControl)directionControl.current=claimRhinoDirection;
  // Ctrl while choosing a Rhino Line endpoint is a momentary elevator,
  // rooted at the already confirmed start (not at the moving cursor).
  let lineElevator=false;
  const lineElevatorEligible=()=>{
    const s=sessionRef.current;
    return interactionProfileRef.current==="rhino"&&s?.commandName==="Line"&&
      !s.sketchPencil&&s.pickedPoints.length===1&&!gumballDraggingRef.current;
  };
  const syncLineElevator=(held:boolean,pane:import("../types/blueprint").CameraPreset|undefined)=>{
    const s=sessionRef.current;
    if(!held||!pane||!s||!lineElevatorEligible()){
      if(!lineElevator)return false;
      lineElevator=false;
      return clearRhinoElevator();
    }
    if(lineElevator&&host.activeRhinoElevator(pane))return false;
    if(!lineElevator&&host.hasActiveRhinoElevator())return false;
    lineElevator=host.beginRhinoElevator(pane,s.pickedPoints[0]!,true);
    return lineElevator;
  };
  const noteDirectModifiers=(e:PointerEvent)=>{
    // The mouse receipt is authoritative even if the OS never delivered the
    // earlier Alt key or a cached hover came from a different modifier state.
    setRhinoAlt(interactionProfileRef.current==="rhino"&&e.altKey&&!e.getModifierState("AltGraph")&&
      typeof Node!=="undefined"&&e.target instanceof Node&&wrap.contains(e.target)&&!!paneAtClient(e.clientX,e.clientY));
    if(lineElevator || lineElevatorEligible()) {
      const held=e.ctrlKey&&!e.altKey&&!e.shiftKey&&!e.metaKey;
      syncLineElevator(held,held?paneAtClient(e.clientX,e.clientY)??undefined:undefined);
    }
  };
  const { onContextMenu, onMouseDownCapture, onDoubleClick, onDownCapture, onDown } = createPointerPress(pointHost, wrap, groupClicks, cancelRefresh);
  const { onOrbitKey, onWheelCapture, onMove } = createPointerMove(pointHost, wrap, hover);
  const blueprintPresses = new WeakMap<DownInfo, ReadonlySet<string>>();
  let pressedPreview: ReadonlySet<string> | undefined;
  let ctrlRegisteredSmartPointId: string | null = null;
  const { onUp, onCancel, cancelPaint } = createPointerRelease({
    ...pointHost,
    contextHitAt(x, y, pane, strict, readOnly) {
      // This read-only ray belongs to Blueprint's current publication, not
      // to a replacement graph that arrived while the pointer was held.
      if (readOnly && readOnly !== pressedPreview) return {kind:"blocked"};
      return pointHost.contextHitAt(x, y, pane, strict, readOnly);
    },
  }, wrap, groupClicks, hover.refreshAfterNavigation, (pane) => {
    if (ctrlRegisteredSmartPointId) {
      smartTrack.removePoint(ctrlRegisteredSmartPointId, pane);
      ctrlRegisteredSmartPointId = null;
    }
  });
  const elevatorHandle: ViewportElevatorHandle = {
    active: () => host.hasActiveRhinoElevator?.() ?? false,
    cancel: () => {
      if (!clearRhinoElevator()) return false;
      refreshRhinoPoint();
      return true;
    },
    commitDistance: (raw, units) => host.commitRhinoElevatorDistance?.(raw, units) ?? false,
  };
  if (elevatorControl) elevatorControl.current = elevatorHandle;
  const directCopy=installDirectAltCopy(host,wrap);
  const controls=createExactControlPointerV2(host,wrap),review=bindNativeReviewPointer(host,wrap);
  const captureWithControls=(event:PointerEvent)=>{if(!review.down(event)&&!controls.down(event))onDownCapture(event);};
  const downWithCopy=(event:PointerEvent)=>{
    noteDirectModifiers(event);
    const before=downInfoRef.current, ids=host.callbacksRef.current.blueprintPreviewPick?.ids;
    onDown(event);
    const press=downInfoRef.current;
    if(press&&press!==before&&ids)blueprintPresses.set(press,ids);
    directCopy.down(event);
  };
  const moveWithCopy=(event:PointerEvent)=>{if(review.move(event)||controls.move(event))return;noteDirectModifiers(event);if(!directCopy.move(event))onMove(event);};
  const upWithCopy=(event:PointerEvent)=>{
    if(review.up(event)||controls.up(event))return;
    noteDirectModifiers(event);
    if(directCopy.finish(event,false))return;
    const press=downInfoRef.current, previous=pressedPreview;
    pressedPreview=press?blueprintPresses.get(press):undefined;
    try{onUp(event);}finally{pressedPreview=previous;}
  };
  const cancelWithCopy=(event:PointerEvent)=>{if(!review.up(event,true)&&!controls.up(event,true)&&!directCopy.finish(event,true))onCancel(event);};
  const blurWithCopy=()=>{
    cancelPaint();
    syncLineElevator(false,undefined);
    review.cancel();controls.cancel();directCopy.cancel();
    // A release in another tab or application never reaches this viewport.
    // Do not seed the next Gumball drag from a stale Copy modifier.
    altKeyHeldRef.current=false;
    ctrlKeyHeldRef.current=false;
    ctrlRegisteredSmartPointId=null;
    if(pointerOwner.mode==="dragging")cancelHandleDrag();
    pointerOwner.cancel("canvas");finishGripDrag();downInfoRef.current=null;ctrlDollyRef.current=null;
    setMarquee(null);updateControlsEnabled();onAxisBlur();
  };
  const hide=()=>{if(wrap.ownerDocument.visibilityState==="hidden")blurWithCopy();};
  const loseCanvasFocus=(event:FocusEvent)=>{
    if(event.target===rendererRef.current?.domElement){
      const altChanged=setRhinoAlt(false), elevatorChanged=syncLineElevator(false,undefined);
      if(altChanged||elevatorChanged)refreshRhinoPoint();
    }
  };
  /* Tap Ctrl mid-Gumball-drag toggles Copy (Rhino tap-to-copy, on Ctrl).
     Alt works like native Rhino too: holding/tapping Alt during a drag
     turns Copy on (and keeps it on until pointerup). The held flags also
     seed Copy when Ctrl/Alt was down at drag start; keyup never clears a
     tapped-on Copy — only another Ctrl tap, drag end, or
     finishGumballDrag resets it. */
  const onKeyDownGumballCopy = (e: KeyboardEvent) => {
    /* Q-9B: Esc clears temporary SmartPoints. */
    if (e.key === "Escape") {
      if (clearRhinoElevator()) {
        e.preventDefault();
        refreshRhinoPoint();
        return;
      }
      review.cancel();controls.cancel();directCopy.cancel();
      if (downInfoRef.current?.edgeRecords && pointerOwner.cancel("canvas")) {
        downInfoRef.current = null;
        setMarquee(null);
        updateControlsEnabled();
      }
      if(pointerOwner.mode==="dragging") cancelHandleDrag();
      else cancelFaceDrag();
      const down = downInfoRef.current;
      if (down?.domOnlyMarquee && canPaintOnlyMarquee(down)) {
        pointerOwner.cancel("canvas");
        downInfoRef.current = null;
        setMarquee(null);
        updateControlsEnabled();
      }
      if (downInfoRef.current) downInfoRef.current.orbitRecords = undefined;
      clearRhinoDirection();
      smartTrack.clearPoints();
      return;
    }
    const isAlt = e.key === "Alt" || e.code === "AltLeft" || e.code === "AltRight";
    if ((gumballRef.current?.cutting || gumballRef.current?.surfaceExtruding) &&
        (isAlt || e.key === "Shift" || e.key === "Control" || e.key === "Meta")) {
      e.preventDefault(); cancelHandleDrag(); return;
    }
    if (isAlt) {
      altKeyHeldRef.current = true;
      const canvas=rendererRef.current?.domElement;
      if(interactionProfileRef.current==="rhino" && sessionRef.current && canvas &&
         wrap.ownerDocument.activeElement===canvas&&!e.getModifierState("AltGraph")){
        if(setRhinoAlt(true))refreshRhinoPoint();
        if(!e.ctrlKey&&!e.metaKey&&!e.shiftKey)e.preventDefault();
      }
      if (gumballDraggingRef.current) {
        /* Keep Windows from handing focus to the browser menu bar mid-drag. */
        e.preventDefault();
        if (!latchFaceCopy()) setGumballCopy(true);
      }
      return;
    }
    if (e.key !== "Control" && e.code !== "ControlLeft" && e.code !== "ControlRight") return;
    ctrlKeyHeldRef.current = true;
    if(lineElevatorEligible()&&!e.repeat&&!e.altKey&&!e.shiftKey&&!e.metaKey&&
       wrap.ownerDocument.activeElement===rendererRef.current?.domElement&&
       syncLineElevator(true,host.activePaneRef.current))refreshRhinoPoint();
    if (!e.repeat && !host.hasActiveRhinoElevator?.()) {
      ctrlRegisteredSmartPointId = smartTrack.registerHovered() ?? null;
    }
    if (gumballDraggingRef.current && !e.repeat && !subObjectDragRef.current.copy) {
      setGumballCopy(!gumballCopyRef.current);
    }
  };
  const onKeyUpGumballCopy = (e: KeyboardEvent) => {
    if (e.key === "Alt" || e.code === "AltLeft" || e.code === "AltRight") {
      altKeyHeldRef.current = e.altKey;
      if(setRhinoAlt(e.altKey&&!e.getModifierState("AltGraph")&&interactionProfileRef.current==="rhino"&&
          wrap.ownerDocument.activeElement===rendererRef.current?.domElement))refreshRhinoPoint();
      return;
    }
    if (e.key !== "Control" && e.code !== "ControlLeft" && e.code !== "ControlRight") return;
    ctrlKeyHeldRef.current = false;
    if(syncLineElevator(false,undefined))refreshRhinoPoint();
    ctrlRegisteredSmartPointId = null;
  };

  wrap.addEventListener("contextmenu", onContextMenu);
  const stopProfileTransition=subscribeViewportInteractionTransition(()=>{
    cancelPaint();
    // Release/number entry from the previous controls must not publish a
    // Gumball transform, even while the same group or block remains open.
    review.cancel();controls.cancel();directCopy.cancel();
    cancelGumballNumericInput();
    if(pointerOwner.mode==="dragging"){
      cancelHandleDrag();
      pointerOwner.cancel("gumball");
    }
    pointerOwner.cancel("canvas");
    groupClicks.retire();
    clearPencilDwell();
    altKeyHeldRef.current=false;
    setRhinoAlt(false);clearRhinoDirection();
    ctrlKeyHeldRef.current=false;
    syncLineElevator(false,undefined);
    downInfoRef.current=null;
    ctrlDollyRef.current=null;
    orbitingRef.current=false;
    finishGripDrag(); // completed move samples were already committed
    lastHoverPickRef.current=null;
    cancelRefresh();
    setMarquee(null);
    setHoverSnap(null);
    setHoverScreen(null);
    clearPickMarker();
    updateControlsEnabled();
  });
  const leave=()=>{host.kernelDisplayRef.current?.setComponentHoverV2();host.exactBinding.current?.curve?.hover?.();onLeave();};
  wrap.addEventListener("pointerleave", leave);
  wrap.addEventListener("mousedown", onMouseDownCapture, true);
  wrap.addEventListener("keydown", onAxisKey);
  wrap.addEventListener("pointerdown", captureWithControls, true);
  wrap.addEventListener("pointerdown", downWithCopy);
  wrap.addEventListener("dblclick", onDoubleClick);
  wrap.addEventListener("wheel", onWheelCapture, { capture: true, passive: true });
  window.addEventListener("pointermove", moveWithCopy);
  window.addEventListener("pointerup", upWithCopy);
  window.addEventListener("pointercancel", cancelWithCopy);
  window.addEventListener("keydown", onOrbitKey, true);
  window.addEventListener("keydown", onKeyDownGumballCopy);
  window.addEventListener("keyup", onKeyUpGumballCopy);
  window.addEventListener("keyup", onAxisKeyUp);
  window.addEventListener("blur", blurWithCopy);
  wrap.addEventListener("focusout",loseCanvasFocus);
  wrap.ownerDocument.addEventListener("visibilitychange",hide);

  return () => {
    cancelPaint();review.cancel();controls.cancel();directCopy.cancel();
    cancelRefresh();
    wrap.removeEventListener("contextmenu", onContextMenu);
    clearPencilDwell();
    stopProfileTransition();
    wrap.removeEventListener("pointerleave", leave);
    wrap.removeEventListener("mousedown", onMouseDownCapture, true);
    wrap.removeEventListener("keydown", onAxisKey);
    wrap.removeEventListener("pointerdown", captureWithControls, true);
    wrap.removeEventListener("pointerdown", downWithCopy);
    wrap.removeEventListener("dblclick", onDoubleClick);
    wrap.removeEventListener("wheel", onWheelCapture, { capture: true });
    window.removeEventListener("pointermove", moveWithCopy);
    window.removeEventListener("pointerup", upWithCopy);
    window.removeEventListener("pointercancel", cancelWithCopy);
    window.removeEventListener("keydown", onOrbitKey, true);
    window.removeEventListener("keydown", onKeyDownGumballCopy);
    window.removeEventListener("keyup", onKeyUpGumballCopy);
    window.removeEventListener("keyup", onAxisKeyUp);
    window.removeEventListener("blur", blurWithCopy);
    wrap.removeEventListener("focusout",loseCanvasFocus);
    wrap.ownerDocument.removeEventListener("visibilitychange",hide);
    setRhinoAlt(false);clearRhinoDirection();
    if(directionControl?.current===claimRhinoDirection)directionControl.current=null;
    if(elevatorControl?.current===elevatorHandle)elevatorControl.current=null;
    pointerOwner.cancel("canvas");
    finishGripDrag();
    downInfoRef.current = null;
    ctrlDollyRef.current = null;
    setMarquee(null);
  };
}

export function useViewportPointerFlow(host: PointerFlowHost,directionControl?:{current:(()=>boolean)|null},elevatorControl?:{current:ViewportElevatorHandle|null}) {
  const { canvasWrapRef, axisLock } = host;
  useEffect(() => {
    const wrap = canvasWrapRef.current;
    if (wrap) return bindViewportPointerFlow(host, wrap,directionControl,elevatorControl);
    // Remaining inputs are live refs or stable host callbacks. Changing the ownership ref retires the prior gesture.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [canvasWrapRef, axisLock,directionControl,elevatorControl]);
}
