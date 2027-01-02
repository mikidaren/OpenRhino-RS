import { describe,expect,it,vi } from "vitest";
import type { InteractiveSessionState, InteractiveViewportPointFrame } from "../../../types/blueprint";
import { WORLD_TOP_CPLANE } from "../../../viewport/cplane";
import { createBlueprintPreviewMoveGesture } from "./blueprintPreviewMoveGesture";
function fixture(cursor:[number,number,number]=[2,0,0]){
  let state:InteractiveSessionState|null=null, generation=7;
  const frame:InteractiveViewportPointFrame={plane:WORLD_TOP_CPLANE,preset:"top",anyPane:true};
  const draft={update:vi.fn(async(_v)=>true),confirm:vi.fn(async()=>true),cancel:vi.fn()};
  const ports={session:()=>state,setSession:(s:InteractiveSessionState|null)=>{state=s;},generation:()=>generation,frameCurrent:()=>true,cursor:()=>cursor,report:vi.fn()};
  const tool=createBlueprintPreviewMoveGesture(ports);
  const click=(p:[number,number,number])=>{const s=state!;s.exactDocumentPoint?.(p,{session:s,frame,generation});};
  return {state:()=>state,ports,tool,draft,frame,click,changeGeneration:()=>{generation++;}};
}
describe("Blueprint Move command gesture",()=>{
  it("picks base and destination, waits on the final native stage, commits once",async()=>{
    const f=fixture();expect(f.tool.start(f.draft,f.frame,"m")).toBe(true);f.click([1,0,0]);
    f.tool.hover([2,0,0]);expect(f.draft.update).toHaveBeenLastCalledWith({x:1,y:0,z:0});
    f.click([3,0,0]);await vi.waitFor(()=>expect(f.state()).toBeNull());
    expect(f.draft.update).toHaveBeenLastCalledWith({x:2,y:0,z:0});expect(f.draft.confirm).toHaveBeenCalledTimes(1);expect(f.draft.cancel).not.toHaveBeenCalled();
  });
  it("uses existing command parsing for a relative 600mm input",async()=>{
    const f=fixture();f.tool.start(f.draft,f.frame,"mm");f.click([0,0,0]);f.state()!.exactDocumentText!("r600mm,0,0");
    await vi.waitFor(()=>expect(f.state()).toBeNull());expect(f.draft.update).toHaveBeenLastCalledWith({x:0.6,y:0,z:0});
  });
  it("uses Enter at the current hover and document-unit numeric input",async()=>{
    const f=fixture();f.tool.start(f.draft,f.frame,"m");f.click([0,0,0]);f.tool.hover([2,0,0]);f.state()!.exactDocumentFinish!();
    await vi.waitFor(()=>expect(f.state()).toBeNull());expect(f.draft.update).toHaveBeenLastCalledWith({x:2,y:0,z:0});
    f.tool.start(f.draft,f.frame,"mm");f.click([0,0,0]);f.state()!.exactDocumentText!("600");
    await vi.waitFor(()=>expect(f.state()).toBeNull());expect(f.draft.update).toHaveBeenLastCalledWith({x:0.6,y:0,z:0});
  });
  it("closes a failed confirm and permits the next Move",async()=>{
    const f=fixture();f.draft.confirm.mockRejectedValueOnce(Error("native transaction failed"));
    f.tool.start(f.draft,f.frame,"m");f.click([0,0,0]);f.click([1,0,0]);
    await vi.waitFor(()=>expect(f.state()).toBeNull());expect(f.ports.report).toHaveBeenCalledWith("Move: native transaction failed");
    expect(f.tool.start(f.draft,f.frame,"m")).toBe(true);
  });
  it("cancels on Escape or a replaced viewport generation, never commits stale input",()=>{
    const f=fixture();f.tool.start(f.draft,f.frame,"m");f.click([0,0,0]);f.tool.hover([2,0,0]);f.state()!.exactDocumentCancel!();expect(f.draft.cancel).toHaveBeenCalledTimes(1);expect(f.draft.confirm).not.toHaveBeenCalled();
    f.tool.start(f.draft,f.frame,"m");f.changeGeneration();expect(f.tool.owns()).toBe(false);expect(f.draft.cancel).toHaveBeenCalledTimes(2);
  });
});

describe("Blueprint Move keeps its command-line point history in sync with native staging",()=>{
  it.each(["u","Undo"])("withdraws the painted base and destination on %s, then starts a new base",async undo=>{
    const f=fixture();f.tool.start(f.draft,f.frame,"m");f.click([1,0,0]);f.tool.hover([2,0,0]);
    const retired=f.state()!;
    retired.exactDocumentText!(undo);
    expect(f.state()?.pickedPoints).toEqual([]);
    expect(f.state()?.prompt).toBe("Move: base point");
    expect(f.draft.update).toHaveBeenLastCalledWith({x:0,y:0,z:0});
    retired.exactDocumentPoint!([50,0,0],{session:retired,frame:f.frame,generation:7});
    retired.exactDocumentFinish!();
    retired.exactDocumentCancel!();
    f.state()!.exactDocumentText!("");
    expect(f.state()?.pickedPoints).toEqual([]);
    expect(f.draft.confirm).not.toHaveBeenCalled();
    expect(f.draft.cancel).not.toHaveBeenCalled();
    f.click([3,0,0]);f.click([3,2,0]);
    await vi.waitFor(()=>expect(f.state()).toBeNull());
    expect(f.draft.update).toHaveBeenLastCalledWith({x:0,y:2,z:0});
    expect(f.draft.confirm).toHaveBeenCalledOnce();
  });

  it("preserves the existing explicit world XY base with a nonzero cursor height",()=>{
    const f=fixture([8,9,7]);f.tool.start(f.draft,f.frame,"m");
    f.state()!.exactDocumentText!("w1m,2m");
    expect(f.state()?.pickedPoints).toEqual([[1,2,0]]);
    expect(f.draft.confirm).not.toHaveBeenCalled();
  });

  it.each([
    ["r0.6m,0,0",{x:.6,y:0,z:0}],
    ["R0.6,0,0",{x:.6,y:0,z:0}],
    ["r60cm,-.25m,10",{x:.6,y:-.25,z:.01}],
    ["r60cm,-25cm",{x:.6,y:-.25,z:0}],
    ["@0.6m,0,0",{x:.6,y:0,z:0}],
    ["w100000001m,0,0",{x:1,y:0,z:0}],
  ])("parses %s in the proper relative or world frame",async (raw,offset)=>{
    const f=fixture();f.tool.start(f.draft,f.frame,"mm");f.click([100000000,0,0]);
    f.state()!.exactDocumentText!(raw);
    expect(f.draft.update).toHaveBeenLastCalledWith(offset);
    await vi.waitFor(()=>expect(f.state()).toBeNull());
    expect(f.draft.confirm).toHaveBeenCalledOnce();
  });
});
