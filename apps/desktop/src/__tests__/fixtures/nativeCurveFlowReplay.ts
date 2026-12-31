import {expect} from "vitest";
import receipts from "./nativeCurveFlowReceipts.json";
import {createExactBlueprintEvaluatorV2} from "../../core/blueprint/exactBlueprintBackendV2";
import type {BlueprintPreviewVisual} from "../../types/blueprintPreviewVisual";

// Captured from the actual native Rust host (same evaluate_exact_blueprint_v2
// entry point as WASM). The complete request and response are retained; the
// mocked boundary only transports the recorded native reply.
export function replayCurveFlow(name:keyof typeof receipts.rows) {
  let attempts=0;
  const row=receipts.rows[name];
  return {attempts:()=>attempts,evaluate:createExactBlueprintEvaluatorV2({
    catalog:async()=>JSON.stringify(receipts.catalogue),
    evaluate:async raw=>{attempts++;expect(JSON.parse(raw)).toEqual(row.request);return JSON.stringify(row.reply);},
  })};
}
export function worldCurve(visual:BlueprintPreviewVisual|undefined) {
  expect(visual?.kind).toBe("curve");
  if(visual?.kind!=="curve")throw Error("Missing native curve visual");
  return visual.positions.map(([x,y,z])=>[x+visual.origin.x,y+visual.origin.y,z+visual.origin.z]);
}
export function bounds(points:ReadonlyArray<ReadonlyArray<number>>) {
  return [0,1,2].map(axis=>[Math.min(...points.map(p=>p[axis])),Math.max(...points.map(p=>p[axis]))]);
}
