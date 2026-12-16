import {expect,it} from "vitest";
import {aiExactBoxInput} from "./aiBoxReceipt";

it("converts one explicit mixed-unit request to the shared canonical box input, preserving world centering",()=>{
  expect(aiExactBoxInput("Create one box: width 4.125 m, depth 2750 mm, height 190 cm.")).toEqual({
    dims:[4.125,2.75,1.9],
    placement:{origin:{x:0,y:0,z:-.95},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  });
});

it.each(["Box Width=4 Depth=3 Height=2","Create a schematic massing","Make a box 4 × 3 × 2","Draw a box"])(
  "does not invent canonical dimensions for %s",prompt=>expect(aiExactBoxInput(prompt)).toBeNull(),
);
