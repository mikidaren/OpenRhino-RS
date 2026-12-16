import { expect, it } from "vitest";
import type { CurveData } from "../../types/blueprint";
import { formatMeasurement } from "../../core/measurement";
import { readPreselectedLineLength } from "./preselectedLineLength";

const line: CurveData = {
  id: "line", name: "Shortest path", kind: "Line", closed: false,
  points: [{ x: 0.1, y: 0, z: 0 }, { x: 0.104, y: 0, z: 0 }],
};
const use = (source: CurveData) => readPreselectedLineLength(["line"], false, () => [source]);

it("reads exact represented 3D line geometry in current linear units without rounding tiny lengths away", () => {
  const result = use(line);
  expect(result.kind).toBe("measured");
  if (result.kind !== "measured") throw Error("Expected a measurement.");
  expect(result.name).toBe("Shortest path");
  expect(formatMeasurement(result.metres, 1, "mm")).toBe("4 mm");
  expect(formatMeasurement(result.metres, 1, "ft")).toBe("0.0131233595801 ft");
  expect(use({ ...line, name: undefined, points: [{ x: 0, y: 0, z: 0 }, { x: 3, y: 0, z: 4 }] }))
    .toEqual({ kind: "measured", name: "Line", metres: 5 });
});

it("never reads a scene fallback or measures stale, ambiguous and protected picks", () => {
  const rejectProbe = () => { throw Error("Empty or mixed input must not query geometry."); };
  expect(readPreselectedLineLength([], false, rejectProbe)).toEqual({ kind: "preselect" });
  expect(readPreselectedLineLength(["line"], true, rejectProbe)).toEqual({ kind: "preselect" });
  expect(readPreselectedLineLength(["line", "other"], false, rejectProbe)).toEqual({ kind: "preselect" });
  expect(readPreselectedLineLength(["stale"], false, () => [line])).toEqual({ kind: "unavailable" });
  expect(readPreselectedLineLength(["line"], false, () => [])).toEqual({ kind: "unavailable" });
  expect(readPreselectedLineLength(["line"], false, () => [line, line])).toEqual({ kind: "unavailable" });
});

it("rejects curved, closed, malformed, degenerate or non-finite geometry", () => {
  const invalid: CurveData[] = [
    { ...line, kind: "Arc" },
    { ...line, kind: "Polyline" },
    { ...line, closed: true },
    { ...line, points: [...line.points, line.points[0]!] },
    { ...line, points: [line.points[0]!, line.points[0]!] },
    { ...line, points: [line.points[0]!, { x: Infinity, y: 0, z: 0 }] },
  ];
  for (const source of invalid) expect(use(source)).toEqual({ kind: "unsupported" });
});
