import { describe, expect, it } from "vitest";
import { applyInteractivePoint, applyInteractiveTextInput, startInteractiveSession } from "../../rhino/interactive";
import { createSketchMoveDirection, isSketchMoveDirectionStep } from "./sketchMoveDirection";

const base: [number, number, number] = [3, 4, 5];
const aimed: [number, number, number] = [6, 8, 5];
const authority = { document: {}, revision: 3, viewport: 2 };

function start(name = "Move", ids = ["a"]) {
  return startInteractiveSession(name, {}, ids);
}
function picked(name = "Move", ids = ["a"]) {
  return applyInteractivePoint(start(name, ids), base, "Default", []).session!;
}

describe("SketchUp Move typed distance", () => {
  it("keeps the base and selection with no direction or zero preview", () => {
    const tool = createSketchMoveDirection(), move = picked();
    expect(tool.cursor(move, "1250mm", "m", authority).kind).toBe("need-direction");
    tool.preview(move, base, authority);
    expect(tool.cursor(move, "-1250mm", "m", authority).kind).toBe("need-direction");
    tool.preview(move, [3.00000000000001, 4, 5], authority);
    expect(tool.cursor(move, "1250", "mm", authority).kind).toBe("need-direction");
    expect(move.pickedPoints).toEqual([base]);
    expect(move.selectedTargetIds).toEqual(["a"]);
  });

  it("allows explicit coordinates without inventing an axis", () => {
    const tool = createSketchMoveDirection(), move = picked();
    for (const text of ["3,4,6.25", "@0,0,1.25", "300kg", "Move", "Undo"]) {
      expect(tool.cursor(move, text, "m", authority).kind).toBe("unrestricted");
    }
    expect(applyInteractiveTextInput(move, "3,4,6.25", base, "Default", []).transformAction?.translate).toEqual([0, 0, 1.25]);
  });

  it("allows a new finite preview and preserves signed metric units", () => {
    const tool = createSketchMoveDirection(), move = picked();
    tool.preview(move, [Infinity, 8, 5], authority);
    expect(tool.cursor(move, "1250mm", "m", authority).kind).toBe("need-direction");
    tool.preview(move, aimed, authority);
    const evidence = tool.cursor(move, "-1250mm", "m", authority);
    expect(evidence.kind).toBe("aimed");
    if (evidence.kind !== "aimed") throw Error("Missing direction");
    expect(applyInteractiveTextInput(move, "-1250mm", evidence.cursor, "Default", []).transformAction?.translate).toEqual([-.75, -1, 0]);
    tool.preview(move, base, authority);
    expect(tool.cursor(move, "1250mm", "m", authority).kind).toBe("need-direction");
  });

  it("never borrows a prior Move on reselect, document replacement, new revision, or view mode switch", () => {
    const tool = createSketchMoveDirection(), move = picked();
    tool.preview(move, aimed, authority);
    expect(tool.cursor(picked(), "1250mm", "m", authority).kind).toBe("need-direction");
    for (const next of [{ ...authority, document: {} }, { ...authority, revision: 4 }, { ...authority, viewport: 3 }]) {
      expect(tool.cursor(move, "1250mm", "m", next).kind).toBe("need-direction");
    }
  });

  it("keeps a real preview across corrected input only on the same base, targets and scope", () => {
    const tool = createSketchMoveDirection(), move = picked(), next = picked();
    tool.preview(move, aimed, authority);
    const other = picked("Move", ["b"]);
    tool.continue(move, other, authority);
    expect(tool.cursor(other, "1250mm", "m", authority).kind).toBe("need-direction");
    const changedBase = { ...next, pickedPoints: [[6, 4, 5]] as [number, number, number][] };
    tool.continue(move, changedBase, authority);
    expect(tool.cursor(changedBase, "1250mm", "m", authority).kind).toBe("need-direction");
    tool.continue(move, next, authority);
    expect(tool.cursor(next, "1250mm", "m", authority).kind).toBe("aimed");
  });

  it("preserves validated lock authority and bypasses first pick, Copy, and Rhino's shared parser", () => {
    const tool = createSketchMoveDirection();
    expect(isSketchMoveDirectionStep(start())).toBe(false);
    expect(isSketchMoveDirectionStep(picked("Copy"))).toBe(false);
    expect(tool.cursor(picked(), "1250mm", "m", authority, [3, 5, 5])).toEqual({ kind: "aimed", cursor: [3, 5, 5] });
    expect(applyInteractiveTextInput(picked(), "1250mm", base, "Default", []).transformAction?.translate).toEqual([1.25, 0, 0]);
  });
});
