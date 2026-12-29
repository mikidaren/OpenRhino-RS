import { it, expect } from "vitest";
import { Vector3 } from "three";
import { timeline, type Motion } from "./motion";
import type { Shot } from "./studio";
import { movie } from "./movie";
import { unzipSync } from "three/examples/jsm/libs/fflate.module.js";

const shot: Shot = {
  eye: [5, 0, 2],
  target: [1, 0, 1],
  mm: 42,
  vertical: false,
  ev: 0,
  aperture: 0,
  focus: 5,
  altitude: 40,
  azimuth: 0,
};
const motion: Motion = { kind: "turn", frames: 12, fps: 24, webm: false };
const center = new Vector3(...shot.target);
it("closes a turntable with twelve equal intervals and no duplicated frame", () => {
  const frames = timeline(motion, shot, 2, center, [], 1);
  expect(frames).toHaveLength(12);
  frames.forEach(({ view, style }, i) => {
    const here = new Vector3(...view.position),
      next = new Vector3(...frames[(i + 1) % 12].view.position);
    expect(here.distanceTo(next)).toBeCloseTo(8 * Math.sin(Math.PI / 12));
    expect(view.target).toEqual(shot.target);
    expect(style).toBe(2);
  });
});
it("visits camera knots in selection order and keeps the original lens untouched", () => {
  const views = [2, 7, 1].map((x, i) => ({
    id: String(i),
    name: String(i),
    createdAt: 0,
    position: [x, 0, 2] as Shot["eye"],
    target: shot.target,
  }));
  const path = timeline({ ...motion, kind: "tour", frames: 9 }, shot, 1, center, views, 1);
  expect([0, 4, 8].map((i) => path[i].view.position[0])).toEqual([2, 7, 1]);
  expect(shot.eye).toEqual([5, 0, 2]);
});
it("spans one local day at one fixed camera", () => {
  const solar = { date: "2026-06-21", minutes: 720, north: 0, latitude: 39.9, longitude: 116.4, utc: 8 };
  const frames = timeline({ ...motion, kind: "day", frames: 8 }, shot, 1, center, [], 1, solar);
  expect(frames[0].solar?.minutes).toBe(420);
  expect(frames[7].solar?.minutes).toBe(1110);
  expect(frames.every((f) => f.shot?.eye === shot.eye)).toBe(true);
  expect(solar.minutes).toBe(720);
});
it("retains each ordered PNG when native recording is unavailable and honors cancellation", async () => {
  const controller = new AbortController();
  const frames = [new Blob(["A"]), new Blob(["B"])];
  const notes: string[] = [];
  const run = () =>
    movie(
      frames,
      { ...motion, webm: true },
      controller.signal,
      false,
      () => {},
      (s) => notes.push(s),
    );
  const zip = unzipSync(new Uint8Array(await (await run()).arrayBuffer()));
  expect(Object.keys(zip)).toEqual(["000001.png", "000002.png"]);
  expect([...zip["000002.png"]]).toEqual([66]);
  expect(notes).toHaveLength(1);
  controller.abort();
  await expect(run()).rejects.toMatchObject({ name: "AbortError" });
});
