import {describe,expect,it,vi} from "vitest";
import type {InteractiveSessionState} from "../types/blueprint";
import type {KernelCurveRenderCacheV2} from "./kernelReadProjectionV2";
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
  function reviewFixture(hasReview=true,authored=false){
    let mode:InteractiveSessionState|null=null,owner:object={},current=lease;
    const rows=new Map<string,KernelCurveRenderCacheV2>();
    for(const [i,id] of ["s1","s2","s3"].entries())rows.set(id,{entityId:id,representation:"line",placement:worldXY,positions:[[0,i,0],[5,i,0]]});
    const command=authored?{type:"loft_sections",id:"out",sections:[{},{}]}:{type:"import_brep",archive:JSON.stringify({schema:"tomo.brep/2",id:"out",shells:[{kind:"open"}]})};
    const execute=vi.fn(async()=>({kind:"published"})),prepare=vi.fn(async()=>({kind:"prepared" as const,command})),report=vi.fn();
    let selected:readonly ReturnType<typeof pick>[]=[];
    const tool=createExactSurfacePickToolV2({current:()=>current,mintId:()=>"out",selectedCurves:()=>selected,execute,prepare,report,
      loftReview:hasReview?{session:()=>mode,setSession:n=>mode=n,owner:()=>owner,resolve:h=>rows.get(h.entityId)}:undefined});
    return {tool,execute,prepare,report,rows,cmd:command,mode:()=>mode,pre:(...ids:string[])=>selected=ids.map(i=>pick(i)),
      replaceOwner:()=>{owner={};},changeRevision:()=>{current={...lease,revision:7};}};
  }
  it("preselection does not even prepare; ordered acceptance displays true direction guides before explicit style",async()=>{
    const f=reviewFixture();f.pre("s2","s1");f.tool.start("Loft","","m");await flush();
    expect(f.prepare).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
    const selection=f.mode()!;expect(selection.prompt).toContain("Enter to review");expect(selection.exactTransformPostSelect?.()).toBe(true);
    selection.exactDocumentText!("");await flush();expect(f.prepare).toHaveBeenCalledWith(lease,{type:"loft_curves",bodyId:"out",sections:["s2","s1"]});
    const direction=f.mode()!;expect(direction.options).toEqual({Directions:"Accept"});
    expect(direction.exactCurveConstruction!.preview([0,0,0])?.markers).toEqual([[0,1,0],[0,0,0]]);
    expect(direction.exactCurveConstruction!.preview([0,0,0])?.guideLines).toHaveLength(6);
    direction.exactCurveConstruction!.text("Normal");await f.tool.finish();expect(f.execute).not.toHaveBeenCalled();
    direction.exactCurveConstruction!.text("Directions");const style=f.mode()!;
    expect(style.options).toEqual({Normal:"Create"});style.exactCurveConstruction!.text("Loose");style.exactCurveConstruction!.text("");
    expect(f.execute).not.toHaveBeenCalled();style.exactCurveConstruction!.text("Normal");style.exactCurveConstruction!.text("Normal");await flush();
    expect(f.execute).toHaveBeenCalledOnce();expect(f.execute).toHaveBeenCalledWith(lease,f.cmd);expect(f.mode()).toBeNull();
  });
  it("reviews native authored Loft directions/style before one atomic layer commit",async()=>{
    const f=reviewFixture(true,true),wrapped={type:"document_edit",edit:{kind:"create_on_layer",edit:{geometry:f.cmd}}};
    let current=true;
    const creation={kind:"ready" as const,authored:true,current:()=>current,wrap:vi.fn(()=>({kind:"ready" as const,command:wrapped}))};
    f.pre("s2","s1");f.tool.start("Loft","","m",worldXY,creation);await f.tool.finish();
    expect(f.prepare).toHaveBeenCalledWith(lease,{type:"loft_curves",bodyId:"out",sections:["s2","s1"],authored:true});
    expect(f.execute).not.toHaveBeenCalled();
    f.mode()!.exactCurveConstruction!.text("Directions");f.mode()!.exactCurveConstruction!.text("Normal");await flush();
    expect(f.execute).toHaveBeenCalledOnce();expect(f.execute).toHaveBeenCalledWith(lease,wrapped);
    const stale=reviewFixture(true,true);stale.pre("s1","s2");stale.tool.start("Loft","","m",worldXY,creation);await stale.tool.finish();
    current=false;stale.mode()!.exactCurveConstruction!.text("Directions");await flush();
    expect(stale.execute).not.toHaveBeenCalled();
  });
  it("uses distinct postselected sections in pick order; Esc removes review with no write",async()=>{
    const f=reviewFixture();f.tool.start("Loft","","m");for(const id of ["s3","s1","s2","s1"])await f.tool.pick(pick(id));
    expect(f.prepare).not.toHaveBeenCalled();await f.tool.finish();expect(f.mode()!.selectedTargetIds).toEqual(["s3","s1","s2"]);
    const mode=f.mode()!;f.tool.cancel();mode.exactCurveConstruction!.text("Directions");expect(f.mode()).toBeNull();
    expect(mode.exactCurveConstruction!.preview([1,2,3])).toBeNull();expect(f.execute).not.toHaveBeenCalled();
  });
  it("routes native postselection one certified hit at a time; removal retains order and Enter never repeats Loft",async()=>{
    const f=reviewFixture();f.tool.start("Loft","","m");const mixed={bodies:[],curves:[pick("s1"),pick("s2")]};
    expect(f.tool.selectLoft(mixed,"replace")).toBe("refused");
    const select=(id:string,mode:"replace"|"remove")=>f.tool.selectLoft({bodies:[],curves:[pick(id)]},mode);
    expect(select("s2","replace")).toBe("add");expect(select("s1","replace")).toBe("add");expect(select("s2","remove")).toBe("remove");
    expect(select("s3","replace")).toBe("add");expect(f.mode()!.selectedTargetIds).toEqual(["s1","s3"]);
    f.mode()!.exactDocumentFinish!();await flush();expect(f.mode()!.options).toEqual({Directions:"Accept"});
    expect(f.prepare).toHaveBeenCalledOnce();expect(f.execute).not.toHaveBeenCalled();
  });
  it.each(["owner","revision","resident"] as const)("refuses expired %s at the final style step",async(reason)=>{
    const f=reviewFixture();f.pre("s1","s2");f.tool.start("Loft","","m");await f.tool.finish();f.mode()!.exactCurveConstruction!.text("Directions");
    if(reason==="owner")f.replaceOwner();else if(reason==="revision")f.changeRevision();else f.rows.delete("s1");
    f.mode()!.exactCurveConstruction!.text("Normal");await flush();expect(f.execute).not.toHaveBeenCalled();expect(f.mode()).toBeNull();
  });
  it("does not write without a live direction-review port or open direction evidence",async()=>{
    for(const f of [reviewFixture(false),reviewFixture()]){
      f.pre("s1","s2");f.rows.delete("s1");f.tool.start("Loft","","m");await f.tool.finish();await flush();
      expect(f.execute).not.toHaveBeenCalled();expect(f.mode()).toBeNull();
    }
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
