import { it, expect } from "vitest";
import { Box3, OrthographicCamera, PerspectiveCamera, Vector3 } from "three";
import { matrix, study, designMatrix } from "./matrix";
import { timeline, type Motion } from "./motion";
import { planckColor, fixturePhotometry, readPhotometry } from "./photometry";
import { fitShadow } from "./shadow";
import { position, seasonDate, clock, solarAngles } from "./solar";

const shot = {
  eye: [5, 0, 2] as [number, number, number],
  target: [1, 0, 1] as [number, number, number],
  mm: 42,
  vertical: false,
  ev: 0,
  aperture: 0,
  focus: 5,
  altitude: 40,
  azimuth: 0,
};

const site = { latitude: 39.9, longitude: 116.4, utc: 8, north: 0, date: "2026-06-21", minutes: 720 };

it("matrix: empty and invalid inputs are safe", () => {
  expect(matrix([], [], [], 1)).toEqual([]);
  expect(matrix(null as never, null as never, null as never, NaN)).toEqual([]);
  expect(designMatrix(null as never, null as never)).toEqual([]);
  const tasks = matrix([{ id: "1", name: "v", position: [0, 0, 0], target: [0, 0, 0], createdAt: 0 } as never], [], [], 0);
  expect(designMatrix(tasks, [])).toBe(tasks);
});

it("matrix: study returns four ordered solar frames", () => {
  const frames = study(shot as never, 2, site, false);
  expect(frames).toHaveLength(4);
  expect(frames.map((f) => f.solar?.minutes)).toEqual([540, 720, 900, 1050]);
});

it("motion: timeline handles degenerate frame counts", () => {
  const center = new Vector3(...shot.target);
  const motion: Motion = { kind: "turn", frames: 12, fps: 24, webm: false };
  expect(timeline({ ...motion, frames: 0 }, shot as never, 1, center, [], 1)).toEqual([]);
  const one = timeline({ ...motion, frames: 1 }, shot as never, 1, center, [], 1);
  expect(one).toHaveLength(1);
  expect(Number.isFinite(one[0].view.position[0])).toBe(true);
});

it("motion: tour with zero or one view does not crash", () => {
  const center = new Vector3(...shot.target);
  const motion: Motion = { kind: "tour", frames: 4, fps: 24, webm: false };
  const zero = timeline(motion, shot as never, 1, center, [], 1);
  expect(zero).toHaveLength(4);
  const views = [{ id: "0", name: "0", createdAt: 0, position: [2, 0, 2] as [number, number, number], target: shot.target }];
  const one = timeline(motion, shot as never, 1, center, views as never, 1);
  expect(one).toHaveLength(4);
  for (const f of one) expect(Number.isFinite(f.view.position[0])).toBe(true);
});

it("motion: day without solar does not crash", () => {
  const center = new Vector3(...shot.target);
  const motion: Motion = { kind: "day", frames: 3, fps: 24, webm: false };
  const frames = timeline(motion, shot as never, 1, center, [], 1);
  expect(frames).toHaveLength(3);
});

it("photometry: planckColor stays finite for invalid kelvin", () => {
  for (const k of [NaN, 0, -10, Infinity]) {
    const c = planckColor(k);
    expect(Number.isFinite(c.r)).toBe(true);
    expect(Number.isFinite(c.g)).toBe(true);
    expect(Number.isFinite(c.b)).toBe(true);
  }
});

it("photometry: fixturePhotometry and readPhotometry reject invalid data", () => {
  const lamp = { distance: 0, intensity: 2, photometry: { kelvin: 1000, lumens: -1, size: [1, 1] } } as never;
  const values = fixturePhotometry(lamp);
  expect(values.lumens).toBe(1200);
  expect(readPhotometry({ kelvin: NaN, lumens: 1, size: [1, 1] })).toBeUndefined();
  expect(readPhotometry({ lumens: 1, size: [0, 1] })).toBeUndefined();
});

it("shadow: fitShadow handles empty bounds and degenerate radius", () => {
  const light = new OrthographicCamera(-10, 10, 10, -10, 1, 100);
  light.position.z = 40;
  light.updateMatrixWorld();
  const camera = new PerspectiveCamera(60, 1, 0.1, 5000);
  camera.position.z = 10;
  camera.updateMatrixWorld();
  const before = light.projectionMatrix.clone();
  fitShadow(light, camera, [], 0);
  expect(light.projectionMatrix.equals(before)).toBe(true);
  fitShadow(light, camera, [], 2000);
  expect(light.projectionMatrix.equals(before)).toBe(true);
});

it("shadow: fitShadow handles degenerate sun direction", () => {
  const light = new OrthographicCamera(-10, 10, 10, -10, 1, 100);
  // straight up / zero-length-ish: position equals target center
  light.position.set(0, 0, 0);
  light.lookAt(0, 0, 0);
  light.updateMatrixWorld();
  const camera = new PerspectiveCamera(60, 1, 0.1, 5000);
  camera.position.z = 10;
  camera.updateMatrixWorld();
  const slab = new Box3(new Vector3(-1, -1, -0.1), new Vector3(1, 1, 0));
  expect(() => fitShadow(light, camera, [slab], 2000)).not.toThrow();
});

it("solar: position stays finite at poles", () => {
  const p = position({ ...site, latitude: 90 });
  expect(Number.isFinite(p.altitude)).toBe(true);
  expect(Number.isFinite(p.bearing)).toBe(true);
  const p2 = position({ ...site, latitude: -90 });
  expect(Number.isFinite(p2.altitude)).toBe(true);
});

it("solar: invalid dates do not throw", () => {
  expect(() => position({ ...site, date: "not-a-date" })).not.toThrow();
  expect(() => seasonDate(NaN as never, 0, 8)).not.toThrow();
  expect(seasonDate(NaN as never, 0, 8)).toBe("");
});

it("solar: clock handles negative and non-finite", () => {
  expect(clock(NaN)).toBe("00:00");
  expect(clock(-30)).toBe("23:30");
});

it("solar: solarAngles returns finite values", () => {
  const a = solarAngles(site);
  expect(Number.isFinite(a.altitude)).toBe(true);
  expect(Number.isFinite(a.azimuth)).toBe(true);
});