import { expect, it } from "vitest";
import { scaleCurves } from "./translateCurves";
import { computeInteractivePreview, startInteractiveSession } from "./interactive";
import type { CurveData } from "../types/blueprint";

it("Scale uses the same radial pivot for previews, originals and unlocked copies", () => {
  const scene: CurveData[] = ["a","b","c"].map(id => ({
    id,kind:"Line",closed:false,points:[{x:2,y:3,z:4},{x:-2,y:1,z:1}],
  }));
  const ids = new Set(["a","b","c"]);
  const s = startInteractiveSession("Scale",{},["a"]);
  s.pickedPoints = [[1,2,3],[1,3,3]];
  const expected = [{x:3,y:4,z:5},{x:-5,y:0,z:-1}];
  expect(computeInteractivePreview(s,[3,2,3],[],scene).curves[0]?.points).toEqual(expected);
  const changed = scaleCurves(scene,ids,[1,2,3],2,["b"],["c"]);
  expect(changed.sceneCurves[0]?.points).toEqual(expected);
  expect(changed.selectedCurveIds).toEqual(["a"]);
  const copy = scaleCurves(scene,ids,[1,2,3],2,["b"],["c"],()=>"d");
  expect(copy.sceneCurves.slice(0,3)).toEqual(scene);
  expect(copy.selectedCurveIds).toEqual(["d"]);
  expect(copy.sceneCurves[3]?.points).toEqual(expected);
  expect(scene[0]?.points[0]?.x).toEqual(2);
});
