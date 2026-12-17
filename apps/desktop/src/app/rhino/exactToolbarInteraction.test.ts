import {describe,expect,it,vi} from "vitest";
import {createToolbarBoxInteraction,finishExactBox} from "./exactToolbarBox";

const input={dims:[1,1,1],placement:{}} as never;
describe("Rhino palette terminal interaction",()=>{
  it("suppresses the previous repeat and only restarts the actual palette after settle",()=>{
    const deleted={name:"Delete"},box={name:"Box"};
    const history={current:deleted}, restart=vi.fn();
    const state=createToolbarBoxInteraction(history);
    expect(state.repeatIfCurrent()).toBe(false);
    state.begin(box,restart);
    const job={},mesh=["m"],curves=["c"];
    state.retire(job,()=>[mesh,curves],()=>true);
    expect(history.current).toBe(box);
    expect(state.isPending()).toBe(true);
    // Same barrier covers Enter, Space, RMB and a blank typed submission.
    for(const _ of ["Enter","Space","RMB","blank"])expect(state.repeatIfCurrent()).toBe(true);
    expect(restart).not.toHaveBeenCalled();
    state.settled(job);
    expect(state.repeatIfCurrent()).toBe(true);
    expect(restart).toHaveBeenCalledTimes(1);
    history.current=deleted; // Deliberate new command keeps normal repeat semantics.
    expect(state.repeatIfCurrent()).toBe(false);
  });

  it.each(["mesh","curve","blur","superseded"] as const)("late Rust cannot replace intentional %s state",async(reason)=>{
    const state=createToolbarBoxInteraction<{name:string}>({current:null});
    const revision=state.begin({name:"Box"},()=>{});
    let mesh=["m"],curve=["c"];
    const job={};const confirm=vi.fn(()=>true),cancel=vi.fn(),publish=vi.fn();
    const current=state.retire(job,()=>[mesh,curve],()=>state.revision()===revision);
    const run=finishExactBox(input,current,async()=>{
      if(reason==="mesh")mesh=["other"];
      if(reason==="curve")curve=["other"];
      if(reason==="blur")state.invalidate();
      if(reason==="superseded")state.retire({},()=>[mesh,curve],()=>true);
      return {mesh:{} as never,message:"Rust",confirm,cancel};
    },()=>{},publish);
    await run;
    expect(cancel).toHaveBeenCalledOnce();
    expect(confirm).not.toHaveBeenCalled();
    expect(publish).not.toHaveBeenCalled();
    state.settled(job);expect(state.isPending()).toBe(reason==="superseded");
  });
});
