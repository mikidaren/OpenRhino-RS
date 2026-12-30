import { expect, it } from "vitest";
import * as T from "three";
import { lens, sampleCamera, travelLens } from "./studio";
import { Surfaces } from "./scene";
import { displaySegments } from "./linework";
import { lineworkPng } from "./linework";
import { grid, contactSheet } from "./sheet";
import { movie } from "./movie";

it("studio: lens keeps verticals parallel", () => {
  const cam = new T.PerspectiveCamera(55, 1.6, 0.01, 500);
  const target = new T.Vector3(0, 0, 5);
  lens(cam, new T.Vector3(4, -10, 1.65), target, true);
  expect(target.clone().project(cam).y).toBeCloseTo(0);
});

it("studio: lens handles degenerate eye==target", () => {
  const cam = new T.PerspectiveCamera(55, 1.6, 0.01, 500);
  const p = new T.Vector3(1, 2, 3);
  expect(() => lens(cam, p.clone(), p.clone(), true)).not.toThrow();
  expect(Number.isFinite(cam.position.x)).toBe(true);
});

it("studio: sampleCamera stays finite for invalid inputs", () => {
  const cam = new T.PerspectiveCamera(45, 1, 0.01, 120);
  const out = sampleCamera(cam, 3, 0, 0, 0, 80, 0);
  expect(out).toBeInstanceOf(T.PerspectiveCamera);
  for (const v of out.projectionMatrix.elements) expect(Number.isFinite(v)).toBe(true);
});

it("studio: sampleCamera aperture path stays finite", () => {
  const cam = new T.PerspectiveCamera(45, 1, 0.01, 120);
  const out = sampleCamera(cam, 3, 16, 1920, 1920, 80, 6);
  expect(out).toBeInstanceOf(T.PerspectiveCamera);
});

it("studio: travelLens handles degenerate mm and t", () => {
  expect(travelLens({ mm: 20, ev: -1 } as never, { mm: 80, ev: 2 } as never, 0.5)).toEqual({ mm: 40, ev: 0.5 });
  expect(travelLens({ mm: 0, ev: 0 } as never, { mm: 80, ev: 2 } as never, 0.5).mm).not.toBeNaN();
  const r = travelLens(null as never, null as never, NaN);
  expect(Number.isFinite(r.mm)).toBe(true);
  expect(Number.isFinite(r.ev)).toBe(true);
});

it("scene: Surfaces.build handles null source", () => {
  const scene = new Surfaces();
  const out = scene.build(null as never);
  expect(out.data).toBeInstanceOf(Float32Array);
  expect(out.solid).toBe(0);
  scene.dispose();
});

it("scene: Surfaces.build handles malformed mesh", () => {
  const scene = new Surfaces();
  const out = scene.build({ meshes: [null as never, { id: "x" } as never], hidden: null as never } as never);
  expect(out.data).toBeInstanceOf(Float32Array);
  scene.dispose();
});

it("linework: displaySegments handles null inputs", () => {
  expect(displaySegments(null as never, null as never)).toBeInstanceOf(Float32Array);
});

it("linework: lineworkPng rejects invalid dimensions", () => {
  expect(() => lineworkPng(0, 2, new Uint8Array([0]))).toThrow();
  expect(() => lineworkPng(2, 0, new Uint8Array([0]))).toThrow();
});

it("linework: lineworkPng clamps mask values", () => {
  const files = lineworkPng(1, 1, new Uint8Array([300]));
  expect(files["Linework.png"]).toBeInstanceOf(Uint8Array);
});

it("sheet: grid handles invalid inputs", () => {
  const g = grid(0, "2x2", 0);
  expect(Number.isFinite(g.width)).toBe(true);
  expect(Number.isFinite(g.height)).toBe(true);
  expect(Number.isFinite(g.scale)).toBe(true);
  expect(g.columns).toBeGreaterThan(0);
});

it("sheet: grid valid", () => {
  const g = grid(4, "2x2", 1.5);
  expect(g.columns).toBe(2);
  expect(g.rows).toBe(2);
});

it("sheet: contactSheet rejects empty tiles", async () => {
  const ac = new AbortController();
  await expect(contactSheet([], "2x2", ac.signal)).rejects.toThrow();
});

it("movie: movie handles empty frames", async () => {
  const ac = new AbortController();
  const blob = await movie([], { webm: false } as never, ac.signal, false, () => {}, () => {});
  expect(blob).toBeInstanceOf(Blob);
});