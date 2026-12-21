import { installDirectAltCopy } from "./directAltCopy";
import { subscribeViewportInteractionTransition } from "../rhino/interactionPreference";
import { createWorkspaceGroupClickSeries } from "../rhino/workspaceInteractionDraft";
import { useEffect } from "react";
import type { PointerFlowHost } from "./viewportPointerPorts";
import { createPointerPress } from "./viewportPointerPress";
import { createPointerMove } from "./viewportPointerMove";
import { createPointerRelease } from "./viewportPointerRelease";
import { createPointerHover } from "./viewportPointerHover";

/** Mount once per canvas; pointer capture and release see the same owner and press receipt. */
export function bindViewportPointerFlow(host: PointerFlowHost, wrap: HTMLDivElement) {
  const {
    downInfoRef, pointerOwner, setMarquee, updateControlsEnabled, cancelHandleDrag, cancelFaceDrag,
    canPaintOnlyMarquee, smartTrack, gumballRef, altKeyHeldRef, gumballDraggingRef, latchFaceCopy,
    setGumballCopy, ctrlKeyHeldRef, subObjectDragRef, gumballCopyRef, cancelGumballNumericInput,
    ctrlDollyRef, orbitingRef, finishGripDrag, lastHoverPickRef, setHoverSnap, setHoverScreen,
    clearPickMarker,
  } = host;
  const groupClicks = createWorkspaceGroupClickSeries();
  const hover = createPointerHover(host, wrap);
  const { cancelRefresh, clearPencilDwell, onAxisKey, onAxisKeyUp, onAxisBlur, onLeave } = hover;
  const { onContextMenu, onMouseDownCapture, onDoubleClick, onDownCapture, onDown } = createPointerPress(host, wrap, groupClicks, cancelRefresh);
  const { onOrbitKey, onWheelCapture, onMove } = createPointerMove(host, wrap, hover);
  const { onUp, onCancel } = createPointerRelease(host, wrap, groupClicks, hover.refreshAfterNavigation);
  const directCopy=installDirectAltCopy(host,wrap);
  const downWithCopy=(event:PointerEvent)=>{onDown(event);directCopy.down(event);};
  const moveWithCopy=(event:PointerEvent)=>{if(!directCopy.move(event))onMove(event);};
  const upWithCopy=(event:PointerEvent)=>{if(!directCopy.finish(event,false))onUp(event);};
  const cancelWithCopy=(event:PointerEvent)=>{if(!directCopy.finish(event,true))onCancel(event);};
  const blurWithCopy=()=>{directCopy.cancel();onAxisBlur();};
  /* Tap Ctrl mid-Gumball-drag toggles Copy (Rhino tap-to-copy, on Ctrl).
     Alt works like native Rhino too: holding/tapping Alt during a drag
     turns Copy on (and keeps it on until pointerup). The held flags also
     seed Copy when Ctrl/Alt was down at drag start; keyup never clears a
     tapped-on Copy — only another Ctrl tap, drag end, or
     finishGumballDrag resets it. */
  const onKeyDownGumballCopy = (e: KeyboardEvent) => {
    /* Q-9B: Esc clears temporary SmartPoints. */
    if (e.key === "Escape") {
      directCopy.cancel();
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
      if (gumballDraggingRef.current) {
        /* Keep Windows from handing focus to the browser menu bar mid-drag. */
        e.preventDefault();
        if (!latchFaceCopy()) setGumballCopy(true);
      }
      return;
    }
    if (e.key !== "Control" && e.code !== "ControlLeft" && e.code !== "ControlRight") return;
    ctrlKeyHeldRef.current = true;
    if (!e.repeat) smartTrack.registerHovered();
    if (gumballDraggingRef.current && !e.repeat && !subObjectDragRef.current.copy) {
      setGumballCopy(!gumballCopyRef.current);
    }
  };
  const onKeyUpGumballCopy = (e: KeyboardEvent) => {
    if (e.key === "Alt" || e.code === "AltLeft" || e.code === "AltRight") {
      altKeyHeldRef.current = false;
      return;
    }
    if (e.key !== "Control" && e.code !== "ControlLeft" && e.code !== "ControlRight") return;
    ctrlKeyHeldRef.current = false;
  };

  wrap.addEventListener("contextmenu", onContextMenu);
  const stopProfileTransition=subscribeViewportInteractionTransition(()=>{
    // Release/number entry from the previous controls must not publish a
    // Gumball transform, even while the same group or block remains open.
    directCopy.cancel();
    cancelGumballNumericInput();
    if(pointerOwner.mode==="dragging"){
      cancelHandleDrag();
      pointerOwner.cancel("gumball");
    }
    pointerOwner.cancel("canvas");
    groupClicks.retire();
    clearPencilDwell();
    altKeyHeldRef.current=false;
    ctrlKeyHeldRef.current=false;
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
  wrap.addEventListener("pointerleave", onLeave);
  wrap.addEventListener("mousedown", onMouseDownCapture, true);
  wrap.addEventListener("keydown", onAxisKey);
  wrap.addEventListener("pointerdown", onDownCapture, true);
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

  return () => {
    directCopy.cancel();
    cancelRefresh();
    wrap.removeEventListener("contextmenu", onContextMenu);
    clearPencilDwell();
    stopProfileTransition();
    wrap.removeEventListener("pointerleave", onLeave);
    wrap.removeEventListener("mousedown", onMouseDownCapture, true);
    wrap.removeEventListener("keydown", onAxisKey);
    wrap.removeEventListener("pointerdown", onDownCapture, true);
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
    pointerOwner.cancel("canvas");
    finishGripDrag();
    downInfoRef.current = null;
    ctrlDollyRef.current = null;
    setMarquee(null);
  };
}

export function useViewportPointerFlow(host: PointerFlowHost) {
  const { canvasWrapRef, axisLock } = host;
  useEffect(() => {
    const wrap = canvasWrapRef.current;
    if (wrap) return bindViewportPointerFlow(host, wrap);
    // Remaining inputs are live refs or stable host callbacks. Changing the ownership ref retires the prior gesture.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [canvasWrapRef, axisLock]);
}
