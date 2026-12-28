import { expect,it } from "vitest";
import { findCommandSpec,suggestCommands } from "./commands";
import { SUPER_LINE, resolveSketchCommandInput, sketchCommandInput,suggestRhinoCommands,suggestSketchupCommands } from "./sketchSuperLine";

it("makes SuperLine discoverable and executable as a bare tool in both profiles",()=>{
  expect(suggestSketchupCommands("superl",8)[0]?.name).toBe(SUPER_LINE);
  expect(suggestSketchupCommands("line",8)[0]?.name).toBe(SUPER_LINE);
  expect(suggestCommands("line",8)[0]?.name).toBe("Line");
  expect(findCommandSpec(SUPER_LINE)).toBeNull();
  expect(sketchCommandInput(" superline ",true,false)).toBe("Line");
  for(const text of ["SuperLine From=1,2,3","Line","Line From=1,2,3"])expect(sketchCommandInput(text,true,false)).toBe(text);
  expect(sketchCommandInput(SUPER_LINE,true,true)).toBe(SUPER_LINE);
  expect(sketchCommandInput(SUPER_LINE,false,false)).toBe(SUPER_LINE);
  const custom={Line:"Box",SuperLine:"Move"};
  expect(resolveSketchCommandInput(SUPER_LINE,true,false,custom)?.spec.name).toBe("Line");
  expect(resolveSketchCommandInput("Line",true,false,custom)?.spec.name).toBe("Box");
  expect(resolveSketchCommandInput(SUPER_LINE,false,false,custom)?.spec.name).toBe(SUPER_LINE);
  expect(suggestRhinoCommands("superl",8)[0]?.name).toBe(SUPER_LINE);
  expect(suggestRhinoCommands("line",8)[0]?.name).toBe("Line");
  expect(resolveSketchCommandInput("Line",false,false)?.spec.name).toBe("Line");
});

it("preserves exact command authority through SketchUp discovery and dispatch without changing SuperLine",()=>{
  const exact={authority:"exactV2"} as const;
  const aliases={Line:"Box",FaceInsetAlias:"OffsetFace"};
  expect(resolveSketchCommandInput("FaceInsetAlias Distance=-250mm",true,false,aliases)).toBeNull();
  expect(resolveSketchCommandInput("FaceInsetAlias Distance=-250mm",true,false,aliases,exact)).toMatchObject({
    spec:{name:"OffsetFace"},rawArgs:"Distance=-250mm",
  });
  expect(resolveSketchCommandInput(SUPER_LINE,true,false,aliases,exact)?.spec.name).toBe("Line");
  expect(resolveSketchCommandInput("Line",true,false,aliases,exact)?.spec.name).toBe("Box");
  expect(suggestSketchupCommands("Off",30,aliases,exact).some(s=>s.name==="OffsetFace")).toBe(true);
  expect(suggestSketchupCommands("Off",30,aliases).some(s=>s.name==="OffsetFace")).toBe(false);
  expect(suggestSketchupCommands("MoveEdge",1,undefined,exact)[0]?.summary).toContain("selected exact edge");
});
