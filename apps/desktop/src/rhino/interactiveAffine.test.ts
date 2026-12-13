import { expect, it } from "vitest";
import { affinePointTransform } from "../core/geometry/localOps";
import type { CurveData } from "../types/blueprint";
import { interactiveAffine } from "./interactiveAffine";
import { editCurves } from "./translateCurves";

const line: CurveData = {id:"a",kind:"Line",closed:false,points:[{x:5,y:4,z:9},{x:8,y:3,z:2}]};

it("curve and cage agree under all ordinary transforms, including an offset mirror plane", () => {
  for (const kind of ["move","copy","scale","scale2d","rotate","mirror"] as const) {
    const plan = interactiveAffine({kind,targetIds:["a"],pivot:[1,2,3],mirrorOrigin:[3,1,0],
      mirrorNormal:[-1,1,0],scaleFactor:2,rotateDegZ:37,translate:[-1,3,2]})!;
    const map = affinePointTransform(plan.affine);
    const curve = plan.edit(line);
    line.points.forEach(({x,y,z},i) => {
      const expected = map([x,y,z]);
      const p = curve.points[i]!;
      [p.x,p.y,p.z].forEach((v,j) => expect(v).toBeCloseTo(expected[j]!,10));
    });
    expect(plan.copy).toBe(kind === "copy");
  }
});

it("explicit Copy allocates only for editable targets and never treats specialized actions as Move", () => {
  const scene = [line,{...line,id:"locked"},{...line,id:"hidden"}];
  const targetIds = ["a","locked","hidden"];
  const plan = interactiveAffine({kind:"scale2d",targetIds,copy:true,scaleFactor:2})!;
  let created = 0;
  const result = editCurves(scene,new Set(targetIds),plan.edit,["locked"],["hidden"],
    plan.copy ? () => "copy-" + ++created : undefined);
  expect(result.selectedCurveIds).toEqual(["copy-1"]);
  expect(result.sceneCurves.slice(0,3)).toEqual(scene);
  expect(result.sceneCurves[3]?.points[0]).toEqual({x:10,y:8,z:9});
  expect(line.points[0]).toEqual({x:5,y:4,z:9});
  for (const kind of ["scale1d","array_linear","array_rect","array_polar"] as const)
    expect(interactiveAffine({kind,targetIds})).toBeNull();
});
