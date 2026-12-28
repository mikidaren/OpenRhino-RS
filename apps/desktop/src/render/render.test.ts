import { expect, it } from "vitest";
import * as T from "three";
import { lens, sampleCamera, travelLens } from "./studio";
import { Surfaces } from "./scene";
import { serializeTomo3DProjectStrict } from "../core/projectIO";

it("keeps verticals parallel while preserving the selected target", () => {
  const cam = new T.PerspectiveCamera(55, 1.6, 0.01, 500);
  const target = new T.Vector3(0, 0, 5);
  lens(cam, new T.Vector3(4, -10, 1.65), target, true);
  expect(target.clone().project(cam).y).toBeCloseTo(0);
  expect(new T.Vector3(3, 1, 0).project(cam).x).toBeCloseTo(new T.Vector3(3, 1, 8).project(cam).x);
});
it("keeps the focal plane fixed when moving across the aperture", () => {
  const cam = new T.PerspectiveCamera(45, 1, 0.01, 120);
  const a = sampleCamera(cam, 3, 16, 1920, 1920, 0, 6);
  const b = sampleCamera(cam, 3, 16, 1920, 1920, 80, 6);
  const delta = (z: number) => new T.Vector3(1, 0, z).project(a).distanceTo(new T.Vector3(1, 0, z).project(b));
  expect(delta(-6)).toBeCloseTo(0, 7);
  expect(delta(-1)).toBeGreaterThan(0.01);
});
it("preserves camera, exposure and sky in project named views", () => {
  const render = {
    mm: 48,
    vertical: true,
    ev: -0.5,
    altitude: 37,
    azimuth: -120,
    aperture: 12,
    focus: 8,
    sky: "venice_sunset",
    visible: false,
  };
  const raw = serializeTomo3DProjectStrict({
    name: "house",
    namedViews: [{ id: "front", name: "Front", position: [2, 1, 3], target: [0, 0, 0], createdAt: 5, render }],
  });
  expect(JSON.parse(raw).namedViews[0].render).toEqual(render);
});
it("packs visible triangle buffers in opaque then transparent order", () => {
  const scene = new Surfaces();
  const mesh = {
    name: "panel",
    layer: "Default",
    color: [255, 0, 0] as [number, number, number],
    positions: [
      [0, 0, 0],
      [1, 0, 0],
      [0, 1, 0],
    ] as [number, number, number][],
    normals: [],
    indices: [0, 1, 2],
    edges: [],
  };
  const { solid, data } = scene.build({
    meshes: [
      { ...mesh, id: "glass", opacity: 0.3 },
      { ...mesh, id: "wall" },
      { ...mesh, id: "roof" },
    ],
    hidden: ["roof"],
  });
  expect(solid).toBe(3);
  expect(data).toHaveLength(72);
  expect(data[9]).toBe(1);
  expect(data[45]).toBeCloseTo(0.3);
  scene.dispose();
});

it("travels continuously across different saved lenses and exposures", () => {
  const a = { mm: 20, ev: -1 },
    b = { mm: 80, ev: 2 };
  expect(travelLens(a, b, 0)).toEqual(a);
  expect(travelLens(a, b, 0.5)).toEqual({ mm: 40, ev: 0.5 });
  expect(travelLens(a, b, 1)).toEqual(b);
});

it("keeps radiance on the emitting triangles when transparent groups are moved to the end", () => {
  const geometry = new T.PlaneGeometry();
  geometry.clearGroups();
  geometry.addGroup(0, 3, 0);
  geometry.addGroup(3, 3, 1);
  const glass = new T.MeshStandardMaterial({ opacity: 0.4, emissive: 0xff0000, emissiveIntensity: 2 });
  const panel = new T.MeshStandardMaterial({ emissive: 0x0000ff, emissiveIntensity: 4 });
  const mesh = new T.Mesh(geometry, [glass, panel]);
  const scene = new Surfaces();
  const source = { meshes: [], hidden: [], furniture: [mesh] };
  const { solid, emission } = scene.build(source);
  expect(solid).toBe(3);
  expect([...emission]).toEqual([0, 0, 4, 2, 0, 0]);
  glass.emissiveIntensity = panel.emissiveIntensity = 0;
  expect(scene.build(source).emission).toHaveLength(0);
  scene.dispose();
  geometry.dispose();
  glass.dispose();
  panel.dispose();
});
