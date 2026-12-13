import { expect, it } from "vitest";
import type { CurveData } from "../types/blueprint";
import { beginFillet, applyFilletEdit } from "../rhino/filletCommand";
import { resolveCommandInput } from "../rhino/commands";
import { applyInteractiveTextInput, computeInteractivePreview, finishInteractiveSession } from "../rhino/interactive";

const lines: CurveData[] = [
  {kind:"Line",id:"a",name:"A",layer:"Plan",closed:false,points:[{x:0,y:0,z:8},{x:12,y:0,z:8}]},
  {kind:"Line",id:"b",name:"B",layer:"Plan",closed:false,points:[{x:0,y:6,z:8},{x:0,y:0,z:8}]},
];
function run(raw: string) {
  const parsed = resolveCommandInput(raw)!;
  expect(parsed.spec.name).toBe("Fillet");
  return beginFillet(lines,parsed.options,"mm",parsed.hasExplicitArgs);
}

it("previews a radius change without touching either line; one edit preserves ownership", () => {
  const original = structuredClone(lines);
  const session = run("FilletCrv").session!;
  const staged = applyInteractiveTextInput(session,"1500",[0,0,0],"Default",[],"mm").session!;
  const preview = computeInteractivePreview(staged,[2,2,8],[]).curves;
  expect(preview).toHaveLength(3);
  expect(lines).toEqual(original);
  const edit = finishInteractiveSession(staged,"Default").fillet!;
  expect(edit.arc).toEqual(preview[0]);
  const scene = applyFilletEdit(lines,edit,{...edit.arc,id:"arc"})!;
  expect(scene.map(c=>c.id)).toEqual(["a","b","arc"]);
  expect(scene[0]!.points[0]!.x).toBeCloseTo(1.5,12);
  expect(scene[1]!.points[1]!.y).toBeCloseTo(1.5,12);
  expect(scene[0]!.layer).toBe("Plan");
  expect(lines).toEqual(original);
  expect(applyFilletEdit(original,edit,edit.arc)).toBeNull();
});

it("explicit Trim=No keeps source objects, only adds the arc", () => {
  const edit = run("Fillet Radius=150cm Trim=No").fillet!;
  const result = applyFilletEdit(lines,edit,edit.arc)!;
  expect(result[0]).toBe(lines[0]);
  expect(result[1]).toBe(lines[1]);
  expect(edit.arc.points[0]!.x).toBeCloseTo(1.5,12);
});

it("rejects unsupported modes and impossible radii without committing", () => {
  for (const cmd of ["Fillet 7m","Fillet Radius=0","Fillet Join=Yes"]) expect(run(cmd).status).toBe("cancel");
  const s = applyInteractiveTextInput(run("Fillet").session!,"8m",[0,0,0],"Default",[]).session!;
  expect(computeInteractivePreview(s,[0,0,0],[]).curves).toHaveLength(0);
  expect(finishInteractiveSession(s,"Default").status).toBe("continue");
});
