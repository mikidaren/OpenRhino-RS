import { expect, it } from "vitest";
import type { CurveDisplayInput } from "./curveDisplayPrefix";
import { certifyIdleCurveIds, idleCurveSelectionStamp } from "./idleCurveSelection";

function curve(id: string, kind: "Line" | "Arc" = "Line"): CurveDisplayInput {
  const points = [{ x: 0, y: 0, z: 0 }, { x: 1, y: 1, z: 0 }];
  if (kind === "Arc") points.push({ x: 2, y: 0, z: 0 });
  return { curve: { id, kind, points, closed: false }, standalone: true, isLockedCurve: false, curveIndex: 0 };
}

it("certifies multiple ordinary lines and arcs; stamps only the current known selection", () => {
  const known = certifyIdleCurveIds([curve("line"), curve("arc","Arc")]);
  expect(known).toEqual(new Set(["line", "arc"]));
  const selection = ["line","arc"];
  expect(idleCurveSelectionStamp(known,selection)).toBe(selection);
  expect(idleCurveSelectionStamp(known,["arc","gone"])).toBeUndefined();
  expect(idleCurveSelectionStamp(known,[])).toBeUndefined();
  expect(idleCurveSelectionStamp(undefined,selection)).toBeUndefined();
});

it("rejects duplicate, locked, baked, non-standalone, non-Line/Arc and non-finite sources", () => {
  const ordinary=curve("ordinary"), other=curve("other");
  expect(certifyIdleCurveIds([])).toBeUndefined();
  for (const invalid of [
    curve("ordinary"),
    {...other,isLockedCurve:true},
    {...other,standalone:false},
    {...other,curve:{ ...other.curve, closed:true }},
    {...other,curve:{ ...other.curve, bakeSource:{} as NonNullable<typeof other.curve.bakeSource> }},
    {...other,curve:{ ...other.curve, kind:"Polyline" as const }},
    {...other,curve:{ ...other.curve, points:[...other.curve.points,{x:1,y:2,z:0}] }},
    {...other,curve:{ ...other.curve, points:[{x:Infinity,y:0,z:0},other.curve.points[1]] }},
  ]) expect(certifyIdleCurveIds([ordinary,invalid])).toBeUndefined();
});
