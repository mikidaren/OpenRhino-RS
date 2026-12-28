import { expect, it } from "vitest";
import { createSceneLight } from "../viewport/lights";
import { packFixtures, sceneFixtures } from "./fixtures";
import type { Tomo3DNamedView } from "../core/projectIO";

it("uses saved fixture states, including scenes with every light off", () => {
  const lamp = createSceneLight("Spotlight");
  const live = [lamp];
  const view: Tomo3DNamedView = {
    id: "night", name: "Night", createdAt: 0, position: [1, 2, 3], target: [0, 0, 0],
    scene: { mask: ["lights"], lights: [] },
  };
  expect(sceneFixtures(view, live)).toEqual([]);
  view.scene = { mask: ["camera"], lights: [] };
  expect(sceneFixtures(view, live)).toBe(live);
  view.scene = { mask: ["lights"], lights: [{ ...lamp, enabled: false }] };
  expect(packFixtures(sceneFixtures(view, live), 1)).toHaveLength(0);
});

it("packs equal illumination for metre and millimetre versions of a scene", () => {
  const light = createSceneLight("Spotlight", {
    position: [0,0,2], target: [0,0,0], distance: 9, angleDeg: 30, intensity: 1.5,
  });
  const m = packFixtures([light], 1);
  const mm = packFixtures([{ ...light, position: [0,0,2000], distance: 9000 }], 0.001);
  expect(m[3]).toBe(2);
  expect(mm[6]).toBe(-1);
  expect(mm[14]).toBe(9000);
  expect(mm[8] / 1000000).toBeCloseTo(m[8]);
  expect(mm[7]).toBe(m[7]);
});
