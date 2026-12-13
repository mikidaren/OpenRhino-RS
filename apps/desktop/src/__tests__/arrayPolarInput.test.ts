import { expect, it } from "vitest";
import { polarCopyAngles } from "../rhino/arrayPolarInput";
import { applyInteractiveTextInput, computeInteractivePreview, startInteractiveSession } from "../rhino/interactive";

type Session = ReturnType<typeof startInteractiveSession>;
const type = (s: Session, text: string) => applyInteractiveTextInput(s, text, [99, 2, 1], "Default", []);
function next(s: Session, text: string) {
  const result = type(s, text);
  expect(result.status).toBe("continue");
  return result.session!;
}
const center = (options: Record<string, string> = {}) =>
  next(startInteractiveSession("ArrayPolar", options, ["a", "b"]), "3,4,0");

it("takes count then fill angle, not a cursor-relative distance", () => {
  const s = center();
  expect(s.prompt).toMatch(/number of items/i);
  const counted = next(s, "4");
  expect(counted.prompt).toMatch(/angle to fill/i);
  expect(counted.pickedPoints).toEqual([[3, 4, 0]]);
  expect(type(counted, "180").transformAction).toMatchObject({
    kind: "array_polar", pivot: [3, 4, 0], targetIds: ["a", "b"], arrayCount: 4, rotateDegZ: 180,
  });
});

it("honors registry Count and legacy Items, including mixed case edits and Enter defaults", () => {
  expect(type(center({ Count: "9" }), "").transformAction?.arrayCount).toBe(9);
  const counted = next(center({ items: "8" }), "Count=7");
  expect(type(counted, "").transformAction).toMatchObject({ arrayCount: 7, rotateDegZ: 360 });
  expect(next(counted, "undo").prompt).toMatch(/center/i);
});

it("rejects invalid input without advancing or creating geometry", () => {
  const s = center();
  for (const input of ["1", "2.5", "1e20", "Count=foo"]) expect(next(s, input).stepIndex).toBe(1);
  const counted = next(s, "Items=5");
  expect(next(counted, "0").stepIndex).toBe(2);
  expect(type(counted, "-90").transformAction).toMatchObject({ arrayCount: 5, rotateDegZ: -90 });
});

it.each([
  [180, [60, 120, 180]], [-180, [-60, -120, -180]],
  [360, [90, 180, 270]], [-360, [-90, -180, -270]],
] as const)("preview geometry follows committed fill %i", (fill, expected) => {
  const session = next(center({ Angle: String(fill) }), "4");
  const action = type(session, "").transformAction!;
  expect(polarCopyAngles(action.arrayCount!, action.rotateDegZ!)).toEqual(expected);
  const ghosts = computeInteractivePreview(session, [5, 4, 0], [{
    id: "a", name: "test", layer: "Default", color: [180, 180, 180],
    positions: [[4, 4, 0]], normals: [[0, 0, 1]], indices: [], edges: [],
  }]).meshes;
  expect(ghosts).toHaveLength(3);
  expected.forEach((deg, i) => {
    const p = ghosts[i]!.positions[0]!;
    expect(p[0]).toBeCloseTo(3 + Math.cos(deg * Math.PI / 180));
    expect(p[1]).toBeCloseTo(4 + Math.sin(deg * Math.PI / 180));
  });
});

it("samples actual copy angles including the endpoint without truncating commit", () => {
  expect(polarCopyAngles(1001, 180, 2)).toEqual([0.18, 180]);
  expect(polarCopyAngles(1001, 180)).toHaveLength(1000);
  expect(polarCopyAngles(2, -135)).toEqual([-135]);
});
