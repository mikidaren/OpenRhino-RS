import { describe, expect, it } from "vitest";
import type { RhinoUnitSystem } from "../types/blueprint";
import { applyInteractivePoint as pick, applyInteractiveTextInput as type, computeInteractivePreview as preview,
  startInteractiveSession as start } from "./interactive";

const layer = "Default", targets = ["curve-A"];
const base = [10, 1, 0] as [number, number, number];
const ref = [12, 1, 0] as [number, number, number];
const target = [10, 6, 0] as [number, number, number];
const origin = (copy = "No") => pick(start("Scale", { Copy: copy }, targets), base, layer, []).session!;
const referenced = (copy = "No") => pick(origin(copy), ref, layer, []).session!;

describe("Rhino Scale typed second reference length", () => {
  it.each([["5", "m"], ["5000", "mm"], ["500 cm", "mm"], ["5 m", "ft"]])(
    "%s in %s matches the same viewed, picked target; live Copy and original target are retained",
    (text, unit) => {
      const s = referenced("Yes");
      const path = { kind: "Line" as const, id: "curve-A", closed: false, points: [{ x: 11, y: 2, z: 3 }, { x: 10, y: 3, z: 0 }] };
      const ghost = preview(s, target, [], [path]);
      expect(ghost.curves[0]?.points).toEqual([{ x: 12.5, y: 3.5, z: 7.5 }, { x: 10, y: 6, z: 0 }]);
      const picked = pick(s, target, layer, []);
      const typed = type(s, text, base, layer, [], unit as RhinoUnitSystem);
      const expected = { kind: "scale", scaleFactor: 2.5, pivot: base, copy: true, targetIds: targets };
      expect(picked.transformAction).toMatchObject(expected);
      expect(typed.transformAction).toMatchObject(expected);
      expect(typed.status).toBe("commit");
    },
  );

  it("does not reinterpret a bare factor at the earlier stage or typed world coordinates", () => {
    const immediate = type(origin(), "2.5", base, layer, [], "mm");
    expect(immediate.transformAction?.scaleFactor).toBe(2.5);
    const xyz = type(referenced(), "10,6,0", base, layer, [], "m");
    expect(xyz.transformAction?.scaleFactor).toBe(2.5);
  });

  it("preserves the existing SketchUp bare multiplier and prompt after two picks", () => {
    const started = start("Scale", {}, targets);
    started.scaleLengthMode = "factor";
    const s = pick(pick(started, base, layer, []).session!, ref, layer, []).session!;
    expect(s.prompt).toBe("Second reference point:");
    expect(type(s, "5", base, layer, [], "mm").transformAction?.scaleFactor).toBe(5);
    expect(type(s, "5 m", base, layer, [], "mm").transformAction).toBeUndefined();
    expect(pick(s, target, layer, []).transformAction?.scaleFactor).toBe(2.5);
  });

  it("invalid lengths stay in the command without writing; Undo restores the factor stage", () => {
    const s = referenced();
    for (const value of ["0", "-1 m", "bad", "NaN", "1e309 m", "1e200 m", "1e-200 m"]) {
      const refused = type(s, value, base, layer, [], "m");
      expect(refused.status).toBe("continue");
      expect(refused.session?.pickedPoints).toEqual([base, ref]);
      expect(refused.transformAction).toBeUndefined();
    }
    const unpick = type(s, "Undo", base, layer, [], "mm").session!;
    expect(unpick.pickedPoints).toEqual([base]);
    expect(type(unpick, "3", base, layer, [], "mm").transformAction?.scaleFactor).toBe(3);
    expect(type(s, "", base, layer, [], "mm").transformAction).toBeUndefined();
  });
});
