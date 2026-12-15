import { expect,it } from "vitest";
import { findCommandSpec,suggestCommands } from "./commands";
import { SUPER_LINE, resolveSketchCommandInput, sketchCommandInput,suggestSketchupCommands } from "./sketchSuperLine";

it("makes SuperLine discoverable and executable only as a bare SketchUp tool",()=>{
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
  expect(resolveSketchCommandInput(SUPER_LINE,false,false,custom)?.spec.name).toBe("Move");
});
