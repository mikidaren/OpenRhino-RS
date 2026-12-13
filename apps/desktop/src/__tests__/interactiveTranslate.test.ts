import { describe, expect, it } from "vitest";
import { applyInteractivePoint, computeInteractivePreview, finishInteractiveSession, startInteractiveSession } from "../rhino/interactive";
import type { CurveData } from "../types/blueprint";

const line: CurveData = {id:"line",kind:"Line",name:"Window",layer:"Facade",closed:false,points:[{x:1,y:2,z:4},{x:2,y:2,z:4}]};
describe("Move / Copy ordinary curve targets", () => {
  for (const command of ["Move","Copy"]) it(command+" previews selected curves from the fixed base", () => {
    const start = startInteractiveSession(command,{},["line","mesh"]);
    const base = applyInteractivePoint(start,[0,0,0],"Default",[]).session!;
    const preview = computeInteractivePreview(base,[0.6,0,0],[],[line,{...line,id:"other"}]);
    expect(preview.curves.map(c=>c.points.map(p=>p.x))).toEqual([[1.6,2.6]]);
    const first = applyInteractivePoint(base,[0.6,0,0],"Default",[]);
    expect(first.transformAction?.targetIds).toEqual(["line","mesh"]);
    if (command==="Copy") {
      const second = applyInteractivePoint(first.session!,[1.2,0,0],"Default",[]);
      expect(second.transformAction?.translate).toEqual([1.2,0,0]);
      expect(second.transformAction?.targetIds).toEqual(["line","mesh"]);
      expect(finishInteractiveSession(second.session!,"Default").transformAction).toBeUndefined();
    }
    expect(line.points[0].x).toBe(1);
  });
});

import { translateCurves } from "../rhino/translateCurves";

it("appends once per drop; Move replaces only editable IDs without affecting prior copies", () => {
  const scene = [line,{...line,id:"locked"},{...line,id:"hidden"}];
  const targets = new Set(["line","locked","hidden"]);
  const drop = (input:CurveData[],d:number,id?:string) =>
    translateCurves(input,targets,[d,0,0],["locked"],["hidden"],id ? ()=>id : undefined);
  const first = drop(scene,.6,"one");
  const second = drop(first.sceneCurves,1.2,"two");
  expect(second.sceneCurves.slice(0,3)).toEqual(scene);
  expect(second.selectedCurveIds).toEqual(["two"]);
  const moved = drop(second.sceneCurves,-.5);
  expect(moved.selectedCurveIds).toEqual(["line"]);
  expect(moved.sceneCurves.map(c=>[c.id,c.points[0].x])).toEqual([
    ["line",.5],["locked",1],["hidden",1],["one",1.6],["two",2.2],
  ]);
  expect(moved.sceneCurves.every(c=>c.layer==="Facade")).toBe(true);
});
