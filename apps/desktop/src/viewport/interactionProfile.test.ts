import { describe, expect, it } from "vitest";
import { MOUSE, PerspectiveCamera } from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import {
  isOrbitDrag, middleMouseButton, opensMiddlePopup, rightMouseButton, shouldCtrlDolly,
  type InteractionProfile,
} from "./interactionProfile";

const middle = { button: 1, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false };
const right = { ...middle, button: 2 };

describe("viewport navigation profiles", () => {
  it.each([undefined, "rhino"] as const)("preserves Rhino navigation (%s)", profile => {
    expect(middleMouseButton(profile)).toBe(MOUSE.PAN);
    expect(opensMiddlePopup(profile)).toBe(true);
    expect(rightMouseButton(profile, true)).toBe(MOUSE.ROTATE);
    expect(rightMouseButton(profile, false)).toBe(MOUSE.PAN);
    expect(shouldCtrlDolly(profile, { ...right, ctrlKey: true })).toBe(true);
    expect(shouldCtrlDolly(profile, right)).toBe(false);
    expect(isOrbitDrag(profile, right)).toBe(true);
    expect(isOrbitDrag(profile, middle)).toBe(false);
  });

  it("reserves SketchUp right-click for context and middle drag for navigation", () => {
    expect(opensMiddlePopup("sketchup")).toBe(false);
    expect(rightMouseButton("sketchup", true)).toBeNull();
    expect(rightMouseButton("sketchup", false)).toBeNull();
    expect(shouldCtrlDolly("sketchup", { ...right, ctrlKey: true })).toBe(false);
    expect(isOrbitDrag("sketchup", right)).toBe(false);
    expect(isOrbitDrag("sketchup", middle)).toBe(true);
    expect(isOrbitDrag("sketchup", { ...middle, shiftKey: true })).toBe(false);
  });

  // Use real OrbitControls: double-applying Shift would reverse both gestures.
  function drag(profile: InteractionProfile, shiftKey: boolean) {
    const surface = Object.assign(new EventTarget(), {
      style: {}, clientWidth: 800, clientHeight: 600, getRootNode: () => new EventTarget(),
      setPointerCapture() {}, releasePointerCapture() {},
    });
    const camera = new PerspectiveCamera(45, 4 / 3);
    camera.position.z = 10;
    const controls = new OrbitControls(camera, surface as unknown as HTMLElement);
    controls.mouseButtons.MIDDLE = middleMouseButton(profile);
    const send = (type: string, clientX: number) => surface.dispatchEvent(Object.assign(
      new Event(type), { ...middle, shiftKey, clientX, clientY: 50, pointerType: "mouse", pointerId: 1 },
    ));
    send("pointerdown", 50);
    send("pointermove", 100);
    send("pointerup", 100);
    controls.dispose();
    return { panned: controls.target.length() > 0, rotated: Math.abs(camera.quaternion.y) > 1e-6 };
  }

  it("orbits on MMB and pans on Shift+MMB in SketchUp", () => {
    expect(drag("sketchup", false)).toEqual({ panned: false, rotated: true });
    expect(drag("sketchup", true)).toEqual({ panned: true, rotated: false });
    expect(drag("rhino", false)).toEqual({ panned: true, rotated: false });
  });
});
