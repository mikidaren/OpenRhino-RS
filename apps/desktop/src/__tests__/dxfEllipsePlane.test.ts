import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

it("keeps a quarter-ellipse in its elevation plane, including its rise", () => {
  const doc = parseDxfText([
    0, "SECTION", 2, "ENTITIES", 0, "ELLIPSE", 8, "Arch",
    10, 1, 20, 3, 30, 4, 11, 6, 21, 0, 31, 0, 40, 0.5,
    210, 0, 220, -1, 230, 0, 41, 0, 42, Math.PI / 2, 0, "ENDSEC", 0, "EOF",
  ].join("\n"));
  const scene = cadDocumentToScene(doc, { centerToOrigin: false });
  const points = scene.curves![0].points;
  expect(points[points.length - 1].z).toBeCloseTo(7);
  expect(points.every(p => p.y === 3)).toBe(true);
});
