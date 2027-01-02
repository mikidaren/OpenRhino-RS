import { describe,expect,it,vi } from "vitest";
import type { InteractiveSessionState, InteractiveViewportPointFrame } from "../../../types/blueprint";
import { WORLD_TOP_CPLANE } from "../../../viewport/cplane";
import { createBlueprintPreviewMoveGesture } from "./blueprintPreviewMoveGesture";
function fixture(){
  let state:InteractiveSessionState|null=null, generation=7;
  const frame:InteractiveViewportPointFrame={plane:WORLD_TOP_CPLANE,preset:"top",anyPane:true};
  const draft={update:vi.fn(async(_v)=>true),confirm:vi.fn(async()=>true),cancel:vi.fn()};
  const ports={session:()=>state,setSession:(s:InteractiveSessionState|null)=>{state=s;},generation:()=>generation,frameCurrent:()=>true,cursor:()=>[2,0,0] as [number,number,number],report:vi.fn()};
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
