import { expect, it } from "vitest";
import { createSceneLight } from "../viewport/lights";
import { packFixtures, sceneFixtures } from "./fixtures";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict, type Tomo3DNamedView } from "../core/projectIO";
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";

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
  expect(packFixtures(sceneFixtures(view, live))).toHaveLength(0);
});

it.each([["PointLight", 1], ["Spotlight", 2], ["RectangularLight", 3]] as const)(
  "keeps %s at the same power and scale when the saved display units change",
  (kind, code) => {
    const lamp = createSceneLight(kind, {
      position: [0, 0, 2], target: [0, 0, 0], distance: 9, angleDeg: 30, intensity: 1.5,
      photometry: { lumens: 900, size: [1.25, 0.75] },
    });
    const view: Tomo3DNamedView = {
      id: "fixture", name: "Fixture", createdAt: 0, position: [1, 2, 3], target: [0, 0, 0],
      scene: { mask: ["lights"], lights: [lamp] },
    };
    const reopen = (units: "m" | "mm") => {
      const result = deserializeTomo3DProject(serializeTomo3DProjectStrict({
        name: "Fixture test", options: { ...DEFAULT_RHINO_OPTIONS, units }, lights: [lamp], namedViews: [view],
      }));
      if (!result.ok) throw Error(result.error);
      const project = result.project;
      expect(project.options?.units).toBe(units);
      expect(project.lights).toEqual([lamp]);
      const live = packFixtures(project.lights!);
      expect(packFixtures(sceneFixtures(project.namedViews![0], []))).toEqual(live);
      return live;
    };
    const metres = reopen("m");
    expect(reopen("mm")).toEqual(metres);
    expect(Array.from(metres.slice(0, 4))).toEqual([0, 0, 2, code]);
    expect(metres[6]).toBe(-1);
    expect(metres[8]).toBeGreaterThan(0);
    expect(Array.from(metres.slice(12, 15))).toEqual(code === 3 ? [1.25, 0.75, 0] : [0, 0, 9]);
  },
);
