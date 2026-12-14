import {expect, it} from "vitest";
import {CONTEXT_HOLD_MS, viewportContextHold} from "./viewportContext";

const down = {contextStart:100, ctrlKey:false, shiftKey:false, navigationDragged:false};
const up = {button:2, altKey:false, metaKey:false, ctrlKey:false, shiftKey:false, timeStamp:100+CONTEXT_HOLD_MS};

it("classifies on release, preserving short-click repeat and rejecting round-trip orbit",()=>{
  expect(viewportContextHold(down,up,3.9)).toBe(true);
  expect(viewportContextHold(down,{...up,timeStamp:up.timeStamp-1},0)).toBe(false);
  expect(viewportContextHold(down,up,4)).toBe(false);
  expect(viewportContextHold({...down,navigationDragged:true},up,0)).toBe(false);
});

it("requires an idle start and unmodified right-button release",()=>{
  expect(viewportContextHold({...down,contextStart:undefined},up,0)).toBe(false);
  for (const end of [{button:1},{altKey:true},{ctrlKey:true},{metaKey:true},{shiftKey:true}])
    expect(viewportContextHold(down,{...up,...end},0)).toBe(false);
});
