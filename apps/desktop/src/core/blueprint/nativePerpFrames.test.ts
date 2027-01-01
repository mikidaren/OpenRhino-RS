import {expect,it} from "vitest";
import {buildCatalog} from "./catalog";
import {blueprintNodeHelp} from "./blueprintComponentHelp";
import {supportedBlueprintVisualPorts} from "./blueprintVisualPorts";
it("previews station origins but keeps axes as directions for Vector Display",()=>{
  expect(supportedBlueprintVisualPorts("nurbs.perp_frames")).toEqual(["points"]);
  expect(supportedBlueprintVisualPorts("vector.display")).toEqual(["display"]);
  const spec = buildCatalog().find(n=>n.kind==="nurbs.perp_frames")!;
  expect(spec.outputs.map(p=>p.id)).toEqual(["points","tangents","normals","binormals"]);
  expect(blueprintNodeHelp(spec,"zh-CN").steps.join(" ")).toContain("不是等弧长");
  expect(blueprintNodeHelp(spec,"en").steps.join(" ")).toContain("not equal arc length");
});
