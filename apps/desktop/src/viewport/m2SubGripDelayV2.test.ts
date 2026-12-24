import {expect,it,vi} from "vitest";
import {exactSubGripDragV2,type GripOverlayV2} from "./exactSubGripDragV2";
import type {SketchPullV2Receipt,SketchPullV2Lease} from "./sketchPullInput";

it("keeps final exact subobject drag pending until its actual paint acknowledgement, regardless of asynchronous delay",async()=>{
  vi.useFakeTimers();
  try{
    const receipt={distance:.6,cache:{bodyId:"editable"}} as SketchPullV2Receipt;
    const lease:SketchPullV2Lease={closed:false,preview:vi.fn(async()=>receipt),confirm:vi.fn(async()=>true),markRendered:vi.fn(()=>true),cancel:vi.fn()};
    let overlay:GripOverlayV2|undefined;
    const end=vi.fn(),tool=exactSubGripDragV2(lease,v=>{overlay=v;},()=>true,end);
    tool.sample(.6,true);await Promise.resolve();await Promise.resolve();
    expect(overlay).toBeDefined();expect(lease.confirm).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(15000);
    expect(lease.cancel).not.toHaveBeenCalled();expect(end).not.toHaveBeenCalled();
    overlay!.rendered();await Promise.resolve();await Promise.resolve();
    expect(lease.confirm).toHaveBeenCalledWith(receipt);expect(end).toHaveBeenCalledWith(true);
  }finally{vi.useRealTimers();}
});
