import {describe,expect,it,vi} from "vitest";
import {createExactSurfacePickToolV2} from "./exactSurfacePickToolV2";
const lease={documentId:"live",revision:6};
const pick=(entityId:string,revision=6)=>({kind:"curve" as const,entityId,documentId:lease.documentId,revision});
function fixture(selected:readonly ReturnType<typeof pick>[]=[]){
  let active:typeof lease|undefined=lease;
  const report=vi.fn(),execute=vi.fn(async()=>({kind:"published"})),prepared={type:"sweep2"} as const;
  const prepare=vi.fn(async()=>({kind:"prepared" as const,command:prepared}));
  const tool=createExactSurfacePickToolV2({current:()=>active,prepare,execute,report,mintId:()=>"solid-1",selectedCurves:()=>selected});
  return {tool,prepare,execute,report,prepared,setLease:(x:typeof active)=>{active=x;}};
}
const flush=()=>new Promise(resolve=>setTimeout(resolve,0));
const worldXY={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}} as const;
describe("exact surface picking",()=>{
  it("takes three ordered live picks, ignores duplicates, executes exactly once",async()=>{
    const f=fixture();
    expect(f.tool.start("Sweep2","","m")).toBe(true);
    await f.tool.pick(pick("rail-a"));
    await f.tool.pick(pick("rail-a"));
    await f.tool.pick(pick("rail-b"));
    expect(f.execute).not.toHaveBeenCalled();
    await f.tool.pick(pick("profile"));
    expect(f.prepare).toHaveBeenCalledTimes(1); expect(f.prepare).toHaveBeenCalledWith(lease,{type:"sweep2",bodyId:"solid-1",railA:"rail-a",railB:"rail-b",profile:"profile"});
    expect(f.execute).toHaveBeenCalledTimes(1); expect(f.execute).toHaveBeenCalledWith(lease,f.prepared);
    await f.tool.pick(pick("extra"));
    expect(f.execute).toHaveBeenCalledTimes(1);
  });
  it("converts an explicit Revolve axis and document units before using the sole selected profile",async()=>{
    const f=fixture();
    expect(f.tool.start("Revolve","Origin=1000,0,0 Axis=0,0,1 Angle=90","mm")).toBe(true);
    await f.tool.pick(pick("profile"));
    expect(f.prepare).toHaveBeenCalledWith(lease,{type:"revolve",bodyId:"solid-1",profile:"profile",
      origin:{x:1,y:0,z:0},axis:{x:0,y:0,z:1},radians:Math.PI/2});
  });
  it("does not commit a pending preparation when Esc is pressed or the document advances",async()=>{
    for(const mode of ["cancel","change"] as const){
      const f=fixture();let finish!:()=>void;
      f.prepare.mockImplementationOnce(()=>new Promise(resolve=>{finish=()=>resolve({kind:"prepared",command:f.prepared});}));
      f.tool.start("Sweep1","","m");
      await f.tool.pick(pick("rail"));
      const pending=f.tool.pick(pick("profile"));
      if(mode==="cancel")expect(f.tool.cancel()).toBe(true);
      else f.setLease({...lease,revision:7});
      finish();
      await pending;
      expect(f.execute).not.toHaveBeenCalled();
    }
  });
  it("never starts a guessed Revolve or mixes minted picks across revisions",async()=>{
    const f=fixture();
    f.tool.start("Revolve","","m");
    await f.tool.pick(pick("profile"));
    f.tool.start("Sweep1","","m");
    await f.tool.pick(pick("rail",5));
    await f.tool.pick(pick("profile"));
    expect(f.prepare).not.toHaveBeenCalled();
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("collects distinct live pre-selected curves and auto-commits PlanarSrf on the world XY frame",async()=>{
    const f=fixture([pick("outer"),pick("hole"),pick("outer"),pick("stale",5)]);
    expect(f.tool.start("PlanarSrf","","m")).toBe(true);
    await flush();
    expect(f.prepare).toHaveBeenCalledWith(lease,{type:"planar_srf_curves",bodyId:"solid-1",curves:["outer","hole"],frame:worldXY});
    expect(f.execute).toHaveBeenCalledTimes(1);
  });
  it("waits for Enter before building a post-selected PlanarSrf outer loop and hole on the given frame",async()=>{
    const f=fixture(),frame={origin:{x:1,y:2,z:3},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
    f.tool.start("PlanarSrf","","m",frame);
    await f.tool.pick(pick("outer"));
    await f.tool.pick(pick("hole"));
    expect(f.prepare).not.toHaveBeenCalled();
    expect(await f.tool.finish()).toBe(true);
    expect(f.prepare).toHaveBeenCalledWith(lease,{type:"planar_srf_curves",bodyId:"solid-1",curves:["outer","hole"],frame});
    expect(f.execute).toHaveBeenCalledTimes(1);
  });
  it("refuses to finish an empty PlanarSrf selection",async()=>{
    const f=fixture();
    f.tool.start("PlanarSrf","","m");
    expect(await f.tool.finish()).toBe(true);
    expect(f.report).toHaveBeenCalledWith("info","Exact PlanarSrf: select at least 1 closed coplanar curve before pressing Enter.");
    expect(f.prepare).not.toHaveBeenCalled();
  });
  it("lofts ordered, distinct picks only when Enter is pressed",async()=>{
    const f=fixture();
    f.tool.start("Loft","","m");
    for(const id of ["s1","s2","s3","s2"])await f.tool.pick(pick(id));
    expect(f.prepare).not.toHaveBeenCalled();
    expect(await f.tool.finish()).toBe(true);
    expect(f.prepare).toHaveBeenCalledWith(lease,{type:"loft_curves",bodyId:"solid-1",sections:["s1","s2","s3"]});
  });
  it("pre-selects two Loft sections and commits them in order",async()=>{
    const f=fixture([pick("s1"),pick("s2")]);
    f.tool.start("Loft","","m");
    await flush();
    expect(f.prepare).toHaveBeenCalledWith(lease,{type:"loft_curves",bodyId:"solid-1",sections:["s1","s2"]});
  });
  it("refuses a Loft with fewer than two sections",async()=>{
    const f=fixture();
    f.tool.start("Loft","","m");
    await f.tool.pick(pick("s1"));
    expect(await f.tool.finish()).toBe(true);
    expect(f.report).toHaveBeenCalledWith("info","Exact Loft: select at least 2 curves in order before pressing Enter.");
    expect(f.prepare).not.toHaveBeenCalled();
  });
  it("drops a Loft selection when the document revision advances before Enter",async()=>{
    const f=fixture();
    f.tool.start("Loft","","m");
    await f.tool.pick(pick("s1"));
    await f.tool.pick(pick("s2"));
    f.setLease({...lease,revision:7});
    expect(await f.tool.finish()).toBe(true);
    expect(f.report).toHaveBeenCalledWith("error","Exact Loft: selection expired. No geometry changed.");
    expect(f.prepare).not.toHaveBeenCalled();
  });
});
