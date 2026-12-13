import { expect, it } from "vitest";
import { resolveCommandInput } from "../rhino/commands";
import { buildRecessedSite, parseSiteGrade } from "../core/geometry/siteGrading";
import type { Pt } from "../core/geometry/math";

// Synthetic 24 × 16 m forecourt, 12 × 6 m plaza. Model coordinates are metres.
const outer: Pt[] = [[0,0,1.8],[24,0,2.1],[24,16,2.3],[0,16,2]];
const lip: Pt[] = [[6,5,2],[18,5,2.1],[18,11,2.2],[6,11,2.1]];
function run(input: string, units: "mm" | "m" = "mm") {
  const command = resolveCommandInput("RecessedSite " + input)!;
  return buildRecessedSite(outer, lip, parseSiteGrade(command.rawArgs, units));
}
it("applies exactly 450 mm below each lip point, with suffixes overriding document units", () => {
  const expected = run("Depth=0.45","m");
  for (const [x,y,z] of lip) expect(expected.plaza.positions).toContainEqual([x,y,z-0.45]);
  expect(run("Depth=450")).toEqual(expected);
  expect(run("450")).toEqual(expected);
  expect(run("Depth=450mm","m")).toEqual(expected);
  expect(run("depth = 45 cm")).toEqual(expected);
  expect(run("Depth=.45m")).toEqual(expected);
});
it("uses absolute elevation without applying the catalog Depth default", () => {
  const flat = run("FloorZ=1500").plaza;
  expect(flat.positions.every(p=>p[2] === 1.5)).toBe(true);
  expect(run("FloorZ=1.5m").plaza).toEqual(flat);
  expect(run("FloorZ=-200mm").plaza.positions.every(p=>p[2] === -0.2)).toBe(true);
  expect(()=>run("FloorZ=2000mm")).toThrow(/strictly below/);
});
it("retains the original no-argument 1 m drop and metre-document positional macros", () => {
  expect(run("")).toEqual(run("1","m"));
  expect(run("0.45","m")).toEqual(run("450mm"));
});
it.each(["Depth=450mmx","Depth=", "FloorZ=", "Depth=0", "Depth=-1", "Depth=1e309",
  "Unknown=1","Depth=1m FloorZ=300mm","Depth=1m Depth=2m","450 600","450mm extra"])
 ("rejects invalid or ambiguous input: %s", text=>expect(()=>run(text)).toThrow());
it("rejects a chord crossing a concave outer notch even if all lip vertices are inside",()=>{
  const notch: Pt[] = [...outer.slice(0,3),[14,16,2],[14,8,2],[10,8,2],[10,16,2],outer[3]];
  expect(()=>buildRecessedSite(notch,lip,{depth:0.45})).toThrow(/strictly inside/);
});
