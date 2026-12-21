import { expect, it } from "vitest";
import { MOUSE, Vector3 } from "three";
import { applyPaneMouseProfile, createPaneCameras } from "./cameraController";

// Like the viewport, every camera listens on one canvas. Only the active
// pane should move; a profile switch must not recreate any camera.
it("routes SketchUp navigation in perspective and parallel panes, then restores Rhino", () => {
  const canvas = Object.assign(new EventTarget(), {
    style: {}, clientWidth: 800, clientHeight: 600, getRootNode: () => new EventTarget(),
    setPointerCapture() {}, releasePointerCapture() {},
  });
  const panes = createPaneCameras(canvas as unknown as HTMLElement, 4 / 3);
  const panesToCheck = [...panes.values()].filter(p => ["perspective", "top", "front", "right"].includes(p.preset));
  expect(panesToCheck).toHaveLength(4);
  function send(type: string, button: number, clientX: number, shiftKey = false) {
    canvas.dispatchEvent(Object.assign(new Event(type), {
      button, shiftKey, clientX, clientY: 100, pointerType: "mouse", pointerId: 1,
    }));
  }
  for (const pane of panesToCheck) {
    for (const p of panes.values()) p.controls.enabled = p === pane;
    const others = [...panes.values()].filter(p => p !== pane);
    const before = others.map(p => p.camera.position.clone());
    const start = pane.camera.position.clone();
    const target = pane.controls.target.clone();
    applyPaneMouseProfile(pane.controls, pane.preset, "sketchup");
    expect(pane.controls.mouseButtons.LEFT).toBeNull();
    send("pointerdown", 2, 100);
    send("pointermove", 2, 180);
    send("pointerup", 2, 180);
    expect(pane.camera.position).toEqual(start);
    send("pointerdown", 1, 100);
    send("pointermove", 1, 180);
    send("pointerup", 1, 180);
    expect(pane.camera.position.distanceTo(start)).toBeGreaterThan(.01);
    expect(pane.controls.target).toEqual(target);
    send("pointerdown", 1, 100, true);
    send("pointermove", 1, 180, true);
    send("pointerup", 1, 180, true);
    expect(pane.controls.target.distanceTo(target)).toBeGreaterThan(.01);
    expect(others.map(p => p.camera.position)).toEqual(before);
    applyPaneMouseProfile(pane.controls, pane.preset, "rhino");
    expect(pane.controls.mouseButtons).toEqual({
      LEFT: null, MIDDLE: MOUSE.PAN, RIGHT: pane.preset === "perspective" ? MOUSE.ROTATE : MOUSE.PAN,
    });
  }
  panes.forEach(p => p.controls.dispose());
});

it("points each inactive pane at its committed target before the first rendered frame", () => {
  const canvas = Object.assign(new EventTarget(), {
    style: {}, clientWidth: 800, clientHeight: 600, getRootNode: () => new EventTarget(),
  });
  for (const pane of createPaneCameras(canvas as unknown as HTMLElement, 4 / 3).values()) {
    const aimedAt = pane.controls.target.clone().sub(pane.camera.position).normalize();
    expect(pane.camera.getWorldDirection(new Vector3()).dot(aimedAt)).toBeCloseTo(1, 12);
    const initial = pane.camera.quaternion.clone();
    pane.controls.enabled = true;
    pane.controls.update();
    expect(Math.abs(pane.camera.quaternion.dot(initial))).toBeCloseTo(1, 12);
    pane.controls.dispose();
  }
});
