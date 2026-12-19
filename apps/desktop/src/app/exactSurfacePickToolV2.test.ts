import {describe,expect,it,vi} from "vitest";
import {createExactSurfacePickToolV2} from "./exactSurfacePickToolV2";
const lease={documentId:"live",revision:6};
const pick=(entityId:string,revision=6)=>({kind:"curve" as const,entityId,documentId:lease.documentId,revision});
function fixture(){
  let active:typeof lease|undefined=lease;
  const report=vi.fn(),execute=vi.fn(async()=>({kind:"published"})),prepared={type:"sweep2"} as const;
  const prepare=vi.fn(async()=>({kind:"prepared" as const,command:prepared}));
  const tool=createExactSurfacePickToolV2({current:()=>active,prepare,execute,report,mintId:()=>"solid-1"});
  return {tool,prepare,execute,report,prepared,setLease:(x:typeof active)=>{active=x;}};
}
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
});
