import { expect, it } from "vitest";
import { PerspectiveCamera, Vector3, OrthographicCamera } from "three";
import type { PaneState } from "../viewport/cameraController";
import { buildTomo3DProject, type Tomo3DNamedView } from "../core/projectIO";
import { enabled, nextView, reorder } from "./model";
import { flight, pose } from "./travel";

const v: Tomo3DNamedView = { id: "a", name: "Courtyard", position: [-10, 0, 0], target: [0, 0, 0], createdAt: 1 };
function pane(camera: PaneState["camera"]) {
  camera.position.set(10, 0, 0);
  return {
    camera,
    preset: "perspective",
    target: new Vector3(),
    controls: { target: new Vector3(), update() {} },
  } as PaneState;
}
it("round trips selective scene properties alongside old bookmarks", () => {
  const view: Tomo3DNamedView = {
    ...v,
    id: "b",
    scene: {
      mask: ["layers", "sky"],
      folder: "East",
      layers: { a: false },
      sky: { sky: "studio_small_08", visible: false },
    },
  };
  const list = buildTomo3DProject({ namedViews: [v, view] }).namedViews!;
  expect(list).toEqual([v, view]);
  expect(enabled(list[0], "camera")).toBe(true);
  expect(enabled(list[1], "camera")).toBe(false);
});
it("skips excluded stops and loops in edited order without mutating undo records", () => {
  const b = { ...v, id: "b", scene: { mask: [], excluded: true } },
    c = { ...v, id: "c" };
  const old = [v, b, c],
    list = reorder(old, "a", 2);
  expect(old[0]).toBe(v);
  expect(nextView(list, "c", false)).toBe(v);
  expect(nextView(list, "a", true)).toBe(c);
  expect(nextView(list, "a", false)).toBeUndefined();
  expect(nextView([b], "b", true)).toBeUndefined();
});
it("travels opposite directions without crossing the orbit center and retargets in place", () => {
  const p = pane(new PerspectiveCamera(45, 1));
  const step = flight(pose(p), v, p);
  step(0.5);
  expect(p.camera.position.length()).toBeCloseTo(10);
  const middle = p.camera.position.clone();
  const redirected = flight(pose(p), { ...v, position: [0, 10, 0] }, p);
  redirected(0);
  expect(middle.distanceTo(p.camera.position)).toBeLessThan(1e-9);
  redirected(1);
  expect(p.camera.position.y).toBeCloseTo(10);
});
it("matches frame height across projections", () => {
  const start = pose(pane(new PerspectiveCamera(45, 1)));
  const p = pane(new OrthographicCamera(-10, 10, 10, -10));
  const step = flight(start, { ...v, scene: { mask: ["camera"], height: 5, preset: "front" } }, p);
  step(0);
  expect(pose(p).height).toBeCloseTo(start.height);
  step(1);
  expect(pose(p).height).toBeCloseTo(5);
});

import { differences } from "./model";
import { captureMetadata } from "../app/kernelSessionProjectHostV2";
it("ignores missing objects and leaves unchanged rows free for later document edits", () => {
  expect(differences({ gone: false, door: true, roof: false }, { door: true, roof: true, window: true })).toEqual({
    roof: false,
  });
  expect(differences({ gone: false }, { door: true })).toBeUndefined();
});
it("preserves the native checkpoint after changing scene property order", () => {
  const view: Tomo3DNamedView = {
    ...v,
    scene: {
      mask: ["sky", "camera"],
      description: "Review",
      preset: "top",
      height: 6,
      sky: { sky: "venice_sunset", visible: true },
    },
  };
  expect(captureMetadata({ namedViews: [view] }).namedViews).toEqual([view]);
});

it("reorder ignores unknown ids and clamps the destination", () => {
  const list = [v, { ...v, id: "b" }];
  expect(reorder(list, "missing", 99)).toEqual(list);
  const moved = reorder(list, "a", 99);
  expect(moved.map((x) => x.id)).toEqual(["b", "a"]);
});

it("nextView returns undefined for unknown ids and empty lists", () => {
  expect(nextView([], "a", true)).toBeUndefined();
  expect(nextView([v], "missing", true)).toBeUndefined();
});

it("pose stays finite for zero orthographic zoom", () => {
  const cam = new OrthographicCamera(-10, 10, 10, -10);
  cam.zoom = 0;
  const p = pane(cam);
  const s = pose(p);
  expect(Number.isFinite(s.height)).toBe(true);
});

it("flight stays finite for degenerate vectors and zero render mm", () => {
  const p = pane(new PerspectiveCamera(45, 1));
  p.camera.position.set(0, 0, 0);
  const start = pose(p);
  const step = flight(start, { ...v, position: [0, 0, 0], render: { mm: 0, vertical: false, ev: 0, altitude: 0, azimuth: 0, aperture: 0, focus: 0, sky: "studio", visible: true } as any }, p);
  step(0);
  step(0.5);
  step(1);
  expect(Number.isFinite(p.camera.position.x)).toBe(true);
  expect(Number.isFinite((p.camera as PerspectiveCamera).fov)).toBe(true);
});
