import { expect, it } from "vitest";
import { includesCurveTargets, mirrorCurves } from "./translateCurves";
import { computeInteractivePreview, startInteractiveSession } from "./interactive";
import type { CurveData } from "../types/blueprint";

it("Mirror reflects selected curves across an offset diagonal, without changing type", () => {
  const scene: CurveData[] = ["a","b","c"].map(id => ({
    id,kind:"Line",closed:false,points:[{x:3,y:2,z:4},{x:1,y:3,z:1}],
  }));
  expect(includesCurveTargets("Mirror")).toBe(true);
  const ids = new Set(["a","b","c"]);
  const s = startInteractiveSession("Mirror",{},["a"]);
  s.pickedPoints = [[1,2,3]];
  const preview = computeInteractivePreview(s,[2,3,3],[],scene).curves[0]!;
  expect(preview.points[0]?.x).toBeCloseTo(1);
  expect(preview.points[0]?.y).toBeCloseTo(4);
  expect(preview.points[0]?.z).toBe(4);
  const edit = mirrorCurves(scene,ids,[1,2,3],[-1,1,0],["b"],["c"]);
  expect(edit.sceneCurves[0]?.points[1]?.x).toBeCloseTo(2);
  expect(edit.selectedCurveIds).toEqual(["a"]);
  const copy = mirrorCurves(scene,ids,[1,2,3],[-1,1,0],["b"],["c"],()=>"d");
  expect(copy.sceneCurves.slice(0,3)).toEqual(scene);
  expect(copy.selectedCurveIds).toEqual(["d"]);
  expect(copy.sceneCurves[3]).toMatchObject({kind:"Line",points:edit.sceneCurves[0]!.points});
  expect(scene[0]?.points[0]?.x).toEqual(3);
});
