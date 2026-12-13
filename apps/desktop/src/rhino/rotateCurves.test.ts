import { expect, it } from "vitest";
import { includesCurveTargets, rotateCurves } from "./translateCurves";
import { computeInteractivePreview, startInteractiveSession } from "./interactive";
import type { CurveData } from "../types/blueprint";

it("Rotate uses a common pivot for the preview and selected editable originals or copies", () => {
  const scene: CurveData[] = ["a","b","c"].map(id => ({
    id,kind:"Line",closed:false,points:[{x:3,y:2,z:4},{x:1,y:3,z:1}],
  }));
  expect(includesCurveTargets("Rotate")).toBe(true);
  const ids = new Set(["a","b","c"]);
  const s = startInteractiveSession("Rotate",{},["a"]);
  s.pickedPoints = [[1,2,3],[2,2,3]];
  const preview = computeInteractivePreview(s,[1,3,3],[],scene).curves[0]!;
  expect(preview.points[0]?.x).toBeCloseTo(1);
  expect(preview.points[0]?.y).toBeCloseTo(4);
  expect(preview.points[0]?.z).toBe(4);
  const edit = rotateCurves(scene,ids,[1,2,3],90,["b"],["c"]);
  expect(edit.sceneCurves[0]?.points).toEqual(preview.points);
  expect(edit.selectedCurveIds).toEqual(["a"]);
  const copy = rotateCurves(scene,ids,[1,2,3],90,["b"],["c"],()=>"d");
  expect(copy.sceneCurves.slice(0,3)).toEqual(scene);
  expect(copy.selectedCurveIds).toEqual(["d"]);
  expect(copy.sceneCurves[3]?.points).toEqual(preview.points);
  expect(scene[0]?.points[0]?.x).toEqual(3);
});
