import {expect,it} from "vitest";
import {parseSessionBoxInput} from "./sessionBoxInput";

it("separates picker intent from positive document-unit dimensions",()=>{
  expect(parseSessionBoxInput("","m")).toEqual({kind:"pick"});
  expect(parseSessionBoxInput("Height=2000 Width=4m Depth=300cm","mm")).toEqual({
    kind:"dimensions",box:{dims:[4,3,2],placement:{origin:{x:0,y:0,z:-1},
      x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}}},
  });
});
it.each(["4,3,2","Width=4 Depth=3","Width=4 Width=5 Depth=3 Height=2",
  "Width=4 Depth=3 Height=0","Width=4 Depth=3 Height=-2","Width=4 Depth=3 Height=Infinity",
  "Width=4 Depth=3 Height=2 Center=0,0,0","Width=4 Depth=3 Height=2 Base=0,0,0"])(
  "refuses unsupported input without defaults (%s)",raw=>{
    expect(parseSessionBoxInput(raw,"m")).toEqual({kind:"unsupported"});
  });
