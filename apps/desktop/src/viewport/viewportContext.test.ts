import {expect, it} from "vitest";
import {CONTEXT_HOLD_MS, viewportContextHold, viewportRightAction} from "./viewportContext";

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

it("uses the captured profile and never turns a SketchUp right click into a command", () => {
  const su = { ...down, interactionProfile: "sketchup" as const };
  const click = { ...up, timeStamp: down.contextStart + 1 };
  expect(viewportRightAction(su, click, 0, true)).toBe("menu");
  expect(viewportRightAction(su, up, 0, true)).toBe("menu");
  expect(viewportRightAction({ ...su, contextStart: undefined }, click, 0, true)).toBe("none");
  expect(viewportRightAction({ ...su, navigationDragged: true }, click, 0, true)).toBe("none");
  expect(viewportRightAction(su, click, 4, true)).toBe("none");
  for (const modified of [{ altKey: true }, { ctrlKey: true }, { shiftKey: true }, { metaKey: true }])
    expect(viewportRightAction(su, { ...click, ...modified }, 0, true)).toBe("none");
  expect(viewportRightAction(down, click, 0, true)).toBe("command");
  expect(viewportRightAction(down, up, 0, true)).toBe("menu");
  expect(viewportRightAction(down, click, 4, true)).toBe("refresh");
  for (const press of [su, down]) {
    expect(viewportRightAction(press, click, 0, false)).toBe("none");
    expect(viewportRightAction(press, { ...click, button: 1 }, 0, true)).toBe("none");
  }
});
