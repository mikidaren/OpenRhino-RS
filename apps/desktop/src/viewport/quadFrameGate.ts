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
  const invalidate = () => { dirty = true; };
  function take(now: number, live: boolean): "live" | "wake" | "skip" {
    if (!live && !dirty && (!skipped || now - lastDraw < 1000)) {
      skipped = true;
      return "skip";
    }
    skipped = false;
    dirty = live; // Draw one final, settled frame after animation / drag.
    lastDraw = now;
    return live ? "live" : "wake";
  }
  function listen(canvas: EventTarget) {
    const events = ["pointerdown", "pointermove", "pointerup", "pointerleave", "pointercancel",
      "wheel", "webglcontextrestored"];
    for (const type of events) canvas.addEventListener(type, invalidate, { capture: true, passive: true });
    return () => {
      for (const type of events) canvas.removeEventListener(type, invalidate, { capture: true });
    };
  }
  return { invalidate, take, listen };
}
