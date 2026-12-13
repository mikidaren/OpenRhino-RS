import { expect, it } from "vitest";
import type { CurveData } from "../types/blueprint";
import { beginChamfer, pickChamferLine } from "../rhino/chamferCommand";
import { applyCornerEdit } from "../rhino/cornerEdit";
import { resolveCommandInput } from "../rhino/commands";
import { applyInteractiveTextInput, computeInteractivePreview, finishInteractiveSession } from "../rhino/interactive";

const a: CurveData = {id:"a",name:"A",kind:"Line",closed:false,layer:"Walls",points:[{x:0,y:0,z:8},{x:12,y:0,z:8}]};
const b: CurveData = {id:"b",name:"B",kind:"Line",closed:false,layer:"Walls",points:[{x:0,y:6,z:8},{x:0,y:0,z:8}]};
function run(raw: string, lines = [a,b]) {
  const parsed = resolveCommandInput(raw)!;
  expect(parsed.spec.name).toBe("Chamfer");
  return beginChamfer(lines,parsed.rawArgs,"mm",parsed.hasExplicitArgs);
}

it("interactive distance inputs update only the preview until a single commit", () => {
  const initial = run("ChamferCrv").session!;
  const staged = applyInteractiveTextInput(initial,"1500,750",[0,0,0],"Default",[],"mm").session!;
  const preview = computeInteractivePreview(staged,[2,2,8],[]).curves;
  expect(preview).toHaveLength(3);
  expect(a.points[0]!.x).toBe(0);
  const edit = finishInteractiveSession(staged,"Default").chamfer!;
  expect(edit.line).toEqual(preview[0]);
  const scene = applyCornerEdit([a,b],edit,{...edit.line,id:"bevel"})!;
  expect(scene.map(c=>c.id)).toEqual(["a","b","bevel"]);
  expect(scene[0]!.points[0]!.x).toBeCloseTo(1.5,12);
  expect(scene[1]!.points[1]!.y).toBeCloseTo(.75,12);
  expect(scene[0]!.layer).toBe("Walls");
  expect(applyCornerEdit([a,{...b}],edit,edit.line)).toBeNull();
});

it.each(["Distances=250mm,1m","DistanceA=25cm DistanceB=1000","Distance1=250 Distance2=1000","250 1000"])("preserves pick order independently of scene order: %s", options => {
  const edit = run("Chamfer "+options,[b,a]).chamfer!;
  expect(edit.line.points).toEqual([{x:0,y:.25,z:8},{x:1,y:0,z:8}]);
  const scene = applyCornerEdit([a,b],edit,edit.line)!;
  expect(scene[0]!.points[0]!.x).toBe(1);
  expect(scene[1]!.points[1]!.y).toBe(.25);
});

it.each(["Trim=No","Keep=Yes"])("retains source objects with %s", mode => {
  const edit = run("Chamfer Distances=1m,500mm "+mode).chamfer!;
  const scene = applyCornerEdit([a,b],edit,edit.line)!;
  expect(scene[0]).toBe(a); expect(scene[1]).toBe(b);
  expect(scene).toHaveLength(3);
});

it("rejects ambiguous crossings, duplicate flags, unsupported options and overlength", () => {
  const crossing = {...b,points:[b.points[0]!,{x:0,y:-6,z:8}]};
  expect(run("Chamfer",[a,crossing]).status).toBe("cancel");
  for (const args of ["Trim=Yes Keep=Yes","Join=Yes","Distances=1m,7m","DistanceB=-12","DistanceA=bad"])
    expect(run("Chamfer "+args).status).toBe("cancel");
});

it("uses actual pick order and projected retained sides with crossed lines",()=>{
  const x={...a,points:[{x:-12,y:0,z:8},a.points[1]!]};
  const y={...b,points:[{x:0,y:-6,z:8},b.points[0]!]};
  const first=beginChamfer([],"","m",false).session!;
  const s=pickChamferLine(first,y,[1e-6,4,8]).session!;
  expect(pickChamferLine(s,y,[0,-4,8]).session).toBe(s);
  const second=pickChamferLine(s,x,[-6,2e-6,8]).session!;
  const adjusted=applyInteractiveTextInput(second,"750,1500",[0,0,0],"Default",[],"mm").session!;
  const preview=computeInteractivePreview(adjusted,[0,0,0],[]);
  expect(preview.curves[0]!.points).toEqual([{x:0,y:.75,z:8},{x:-1.5,y:0,z:8}]);
  const edit=finishInteractiveSession(adjusted,"Default").chamfer!;
  expect(edit.original).toEqual([y,x]);
  expect(edit.line.points).toEqual(preview.curves[0]!.points);
  expect(edit.replacements![0]!.points[1]).toEqual(y.points[1]);
  expect(edit.replacements![1]!.points[0]).toEqual(x.points[0]);
});
