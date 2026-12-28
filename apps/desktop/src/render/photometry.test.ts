import { expect, it } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { createSceneLight } from "../viewport/lights";
import { packFixtures, sceneFixtures } from "./fixtures";
import { fixturePhotometry, planckColor, type Photometry } from "./photometry";

it("persists authored light units and independent scene states", () => {
  const photometry: Photometry = { kelvin: 3150, lumens: 1800, size: [0.8, 0.35] };
  const lamp = createSceneLight("RectangularLight", {
    id: "lobby-lamp", photometry, distance: 0.8,
    color: "#" + planckColor(3150).getHexString(),
  });
  const view = {
    id: "night", name: "Night", createdAt: 1, position: [0, 1, 2] as [number, number, number],
    target: [0, 0, 0] as [number, number, number],
    scene: { mask: ["lights" as const], lights: [{ ...lamp, enabled: false }] },
  };
  const result = deserializeTomo3DProject(serializeTomo3DProjectStrict({
    name: "Office", lights: [lamp], namedViews: [view],
  }));
  if (!result.ok) throw Error(result.error);
  expect(result.project.lights).toEqual([lamp]);
  const saved = result.project.namedViews![0];
  expect(sceneFixtures(saved, [lamp])[0]).toEqual({ ...lamp, enabled: false });
  const packed = packFixtures(result.project.lights!);
  expect(packed[12]).toBeCloseTo(0.8);
  expect(packed[13]).toBeCloseTo(0.35);
  expect(planckColor(2700).r).toBeGreaterThan(planckColor(2700).b);
  expect(planckColor(9000).b).toBeGreaterThan(planckColor(9000).r);
});

it("reads legacy fixture width and intensity in the same units used by rendering", () => {
  const lamp = createSceneLight("RectangularLight", { distance: 2.5, intensity: 2 });
  const values = fixturePhotometry(lamp);
  expect(values).toEqual({ lumens: 1200, size: [2.5, 1.5] });
  expect(packFixtures([lamp])).toEqual(packFixtures([{ ...lamp, photometry: values }]));
});
