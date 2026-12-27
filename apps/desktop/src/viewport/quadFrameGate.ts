/**
 * The four panes share a preserved canvas. Skip the whole composite, never
 * just some panes: scissor state and the camera-facing Gumball stay coherent.
 * Keep RAF/control damping alive. A slow safety refresh covers external GPU
 * resource changes without turning a >1s software-render frame into a busy loop.
 */
export function createQuadFrameGate() {
  let dirty = true;
  let lastDraw = -Infinity;
  let skipped = false;
  let afterFrame: Set<()=>void>|undefined;
  const invalidate = () => { dirty = true; };
  function afterNextDrawOpportunity(finish:()=>void) {
    const pending=afterFrame??=new Set();
    pending.add(finish);invalidate();
    return ()=>{pending.delete(finish);};
  }
  function take(now: number, live: boolean): "live" | "wake" | "skip" {
    if (!live && !dirty && (!skipped || now - lastDraw < 1000)) {
      skipped = true;
      return "skip";
    }
    skipped = false;
    dirty = live; // Draw one final, settled frame after animation / drag.
    lastDraw = now;
    if(afterFrame){
      const pending=afterFrame;afterFrame=undefined;
      // The caller draws all panes synchronously after take(). Onscreen
      // drawables acknowledge in this frame's microtasks before we settle.
      queueMicrotask(()=>queueMicrotask(()=>pending.forEach(finish=>finish())));
    }
    return live ? "live" : "wake";
  }
  function listen(canvas: EventTarget, isDomOnlyMove?: (event: Event) => boolean) {
    const events = ["pointerdown", "pointermove", "pointerup", "pointerleave", "pointercancel",
      "wheel", "webglcontextrestored"];
    const onInput = (event: Event) => {
      if (event.type !== "pointermove" || !isDomOnlyMove?.(event)) invalidate();
    };
    for (const type of events) canvas.addEventListener(type, onInput, { capture: true, passive: true });
    return () => {
      for (const type of events) canvas.removeEventListener(type, onInput, { capture: true });
    };
  }
  return { invalidate, take, listen, afterNextDrawOpportunity };
}
