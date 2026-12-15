import { expect, it } from "vitest";
import { applyInteractivePoint, finishInteractiveSession, resetSketchPencilStroke, startInteractiveSession } from "./interactive";

const start = (sketchPencil = false) =>
  startInteractiveSession("Line", {}, [], undefined, undefined, undefined, sketchPencil);
const point = (session: ReturnType<typeof start>, xyz: [number, number, number]) =>
  applyInteractivePoint(session, xyz, "Default", []);

it("commits independent Pencil edges while keeping the exact confirmed endpoint", () => {
  const anchor = point(start(true), [1, 2, 3]).session!;
  const first = point(anchor, [4, 2, 3]);
  expect(first.status).toBe("commit");
  expect(first.newCurves?.[0]?.points).toEqual([{ x: 1, y: 2, z: 3 }, { x: 4, y: 2, z: 3 }]);
  expect(first.session?.pickedPoints).toEqual([[4, 2, 3]]);
  expect(first.session).not.toBe(anchor);
  const second = point(first.session!, [4, 2, 7]);
  expect(second.newCurves?.[0]?.points).toEqual([{ x: 4, y: 2, z: 3 }, { x: 4, y: 2, z: 7 }]);
  expect(second.session?.pickedPoints).toEqual([[4, 2, 7]]);
});
it("refuses an empty edge, resets a stroke without leaving Pencil, and preserves Rhino", () => {
  const anchor = point(start(true), [1, 2, 3]).session!;
  const repeated = point(anchor, [1, 2, 3]);
  expect(repeated.status).toBe("continue");
  expect(repeated.newCurves).toBeUndefined();
  const reset = resetSketchPencilStroke(repeated.session!);
  expect(reset.sketchPencil).toBe(true);
  expect(reset.pickedPoints).toEqual([]);
  expect(finishInteractiveSession(reset, "Default").session).toBeNull();
  const rhino = point(point(start(), [1, 2, 3]).session!, [4, 2, 3]);
  expect(rhino.status).toBe("commit");
  expect(rhino.session).toBeNull();
  expect(rhino.newCurves).toHaveLength(1);
});
