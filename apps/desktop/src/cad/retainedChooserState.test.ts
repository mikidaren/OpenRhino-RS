import {expect,it} from "vitest";
import {finishRetainedChooser} from "./retainedChooserState";

it("clears a stale chooser's busy flag and asks to reopen the same file",()=>{
  const source={}, picker={retainedSource:source,retainedBusy:true,selection:["Doors"],retainedProblem:undefined as string|undefined};
  expect(finishRetainedChooser(picker,source,"Document changed. Reopen the drawing.")).toEqual({
    ...picker,retainedBusy:false,retainedProblem:"Document changed. Reopen the drawing.",
  });
});
it("never clears another request's chooser or recreates a closed picker",()=>{
  const picker={retainedSource:{},retainedBusy:true};
  expect(finishRetainedChooser(picker,{})).toBe(picker);
  expect(finishRetainedChooser(null,{})).toBeNull();
});
it("preserves recoverable refusal and existing choices",()=>{
  const source={}, picker={retainedSource:source,retainedBusy:true,retainedProblem:"Use standard import.",unit:"mm"};
  expect(finishRetainedChooser(picker,source)).toEqual({...picker,retainedBusy:false});
});
