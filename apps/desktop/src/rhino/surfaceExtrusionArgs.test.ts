import { expect, it } from "vitest";
import { surfaceExtrusionArgs } from "./surfaceExtrusionArgs";

it("reads signed explicit heights, respecting document units and an omitted direction", () => {
  expect(surfaceExtrusionArgs("H=2", "m")).toEqual({ height: 2 });
  expect(surfaceExtrusionArgs("-120", "mm")).toEqual({ height: -0.12 });
  expect(surfaceExtrusionArgs("Distance=3cm Solid=Yes", "m")).toEqual({ height: 0.03 });
  expect(surfaceExtrusionArgs("Axis=1,0,-2 Height=-4m", "mm")).toEqual({ height: -4, direction: [1,0,-2] });
});
it("does not substitute a catalog height or silently drop unsupported options", () => {
  for (const args of ["", "0", "Infinity", "H=1mø", "Height=1 H=2", "2 Solid=No", "2 Steps=4",
    "2 DeleteInput=Yes", "2 BothSides=Yes", "2 Direction=1,0", "2 Direction=0,0,0", "2 Direction=0,,1",
    "Direction=1,0,0", "2 Direction=0,1,0 Axis=1,0,0"]) expect(surfaceExtrusionArgs(args, "m"), args).toBeNull();
});
