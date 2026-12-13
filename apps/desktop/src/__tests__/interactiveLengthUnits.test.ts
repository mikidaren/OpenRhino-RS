import { describe, expect, it } from "vitest";
import { applyInteractivePoint, applyInteractiveTextInput, startInteractiveSession } from "../rhino/interactive";
import type { RhinoUnitSystem } from "../types/blueprint";

function picked(cmd: "Move" | "Copy" | "Rotate" | "Scale") {
  const s = applyInteractivePoint(startInteractiveSession(cmd, {}, ["P02"]), [3.6, 0, 0], "Default", []).session;
  if (!s) throw new Error("Expected to accept the base point");
  return s;
}

describe("interactive direct lengths", () => {
  for (const [input, unit] of [["300", "mm"], ["0.3", "m"], ["300 mm", "m"], [".3M", "mm"]] as const) {
    it(`moves P02 by 0.3 m for ${input} under ${unit}`, () => {
      const out = applyInteractiveTextInput(picked("Move"), input, [5, 0, 0], "Default", [], unit);
      expect(out.status).toBe("commit");
      expect(out.transformAction?.targetIds).toEqual(["P02"]);
      expect(3.6 + (out.transformAction?.translate?.[0] ?? NaN)).toBeCloseTo(3.9, 10);
    });
  }
  it("copies signed distances and does not commit invalid lengths", () => {
    const cursor: [number, number, number] = [5, 0, 0];
    const out = applyInteractiveTextInput(picked("Copy"), "-300mm", cursor, "Default", [], "m");
    expect(out.status).toBe("continue");
    expect(out.transformAction?.translate?.[0]).toBeCloseTo(-0.3, 10);
    for (const input of ["300kg", "1e309m"]) {
      const no = applyInteractiveTextInput(picked("Move"), input, cursor, "Default", [], "mm");
      expect(no.status).toBe("continue");
      expect(no.transformAction).toBeUndefined();
      expect(no.session?.pickedPoints).toEqual([[3.6, 0, 0]]);
    }
  });
  it("leaves coordinates, rotation and scale on their existing paths", () => {
    const run = (cmd: "Move" | "Rotate" | "Scale", value: string): ReturnType<typeof applyInteractiveTextInput> =>
      applyInteractiveTextInput(picked(cmd), value, [5, 0, 0], "Default", [], "mm");
    expect(run("Move", "4,0,0").transformAction?.translate?.[0]).toBeCloseTo(0.4, 10);
    expect(run("Rotate", "45").transformAction?.rotateDegZ).toBe(45);
    expect(run("Scale", "2").transformAction?.scaleFactor).toBe(2);
  });
  it("does not discard a placed Copy's bookkeeping on typed Undo", () => {
    const p: [number, number, number] = [3.9, 0, 0];
    const first = applyInteractivePoint(picked("Copy"), p, "Default", []);
    expect(first.transformAction?.kind).toBe("copy");
    if (!first.session) throw new Error("Expected Copy to remain active");
    const undo = applyInteractiveTextInput(first.session, "Undo", p, "Default", []);
    expect(undo.status).toBe("continue");
    expect(undo.transformAction).toBeUndefined();
    expect(undo.session?.pickedPoints).toEqual([[3.6, 0, 0], p]);
    if (!undo.session) throw new Error("Expected Copy to remain active after typed Undo");
    expect(applyInteractiveTextInput(undo.session, "", p, "Default", [])).toMatchObject({
      status: "commit", logMessage: "Copy: 1 copy placed.",
    });
  });
  it("confirms the signed Height option relative to the source curve, not world Z=0", () => {
    const cursor: [number, number, number] = [30, 20, 7];
    const session = startInteractiveSession("ExtrudeCrv", {}, ["outline"], {
      kind: "Rectangle",
      closed: true,
      points: [{ x: 0, y: 0, z: 2 }, { x: 6, y: 0, z: 2 }, { x: 6, y: 3, z: 2 }, { x: 0, y: 3, z: 2 }],
    });
    const staged = applyInteractiveTextInput(session, "Height=-150", cursor, "Default", [], "mm");
    const ready = staged.session;
    if (!ready) throw new Error("Expected to stage extrusion height");
    expect(ready.canFinishWithEnter).toBe(true);

    const refused = applyInteractiveTextInput(ready, "Height=oops", cursor, "Default", [], "mm");
    expect(refused.session?.options.Height).toBe("-0.15 m");
    const out = applyInteractiveTextInput(ready, "", cursor, "Default", [], "m");
    const z = out.newMeshes?.[0]?.positions.map((p) => p[2]) ?? [];
    expect(out.status).toBe("commit");
    expect(Math.min(...z)).toBeCloseTo(1.85, 10);
    expect(Math.max(...z)).toBeCloseTo(2, 10);
  });
});
