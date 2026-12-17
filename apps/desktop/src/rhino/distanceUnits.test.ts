import { expect, it } from "vitest";
import { distanceReport, explicitDistance } from "./distanceExplicit";
import {
  applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview, startInteractiveSession,
} from "./interactive";
import type { RhinoUnitSystem } from "../types/blueprint";

const units:[RhinoUnitSystem,string,string][]=[
  ["mm","240 mm","(100 mm, 0 mm, 0 mm) → (340 mm, 0 mm, 0 mm)"],
  ["m","0.24 m","(0.1 m, 0 m, 0 m) → (0.34 m, 0 m, 0 m)"],
];
it.each(units)("reports identical document units in %s for preview and picked result without writing", (unit, expected, coords) => {
  const explicit=explicitDistance("From=100mm,0,0 To=340mm,0,0")!;
  expect(explicit.length).toBeCloseTo(.24,12);
  const initial=startInteractiveSession("Distance",{},[]);
  const first=applyInteractivePoint(initial,explicit.from,"Default",[],unit);
  expect(first.status).toBe("continue");
  const stage=first.session!;
  const preview=computeInteractivePreview(stage,explicit.to,[],[],unit);
  expect(preview.dimensionLabel).toBe("L "+expected);
  expect(preview.dimensionAnchor).toEqual(explicit.to);
  expect(preview.curves).toEqual([]);
  expect(preview.meshes).toEqual([]);
  const second=applyInteractivePoint(stage,explicit.to,"Default",[],unit);
  expect(second).toEqual({status:"commit",session:null,logMessage:"Distance: "+expected+" — "+coords});
  expect(second.logMessage).toBe(distanceReport(explicit.from,explicit.to,explicit.length,unit));
  expect(applyInteractiveTextInput(stage,"0.34,0,0",explicit.to,"Default",[],unit)).toEqual(second);
  expect(applyInteractiveTextInput(stage,"240mm",explicit.to,"Default",[],unit)).toEqual(second);
});
