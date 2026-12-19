import { beforeEach, expect, it, vi } from "vitest";
import { importExactAppSkpV2 } from "./exactAppSessionV2";

const {invoke}=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock("@tauri-apps/api/core",()=>({invoke}));
const archive=(x:string)=>JSON.stringify({id:x});
const file=()=>new File([Uint8Array.of(1,2,3)],"batch.skp");
const prepared={type:"import_brep_batch",archives:[archive("a"),archive("b")]};
function fixture(withOwner=false, locked=withOwner) {
  const lease={documentId:"owner",revision:withOwner?3:0};
  const execute=vi.fn(async()=>({kind:"published" as const}));
  const owner={controller:{execute}};
  let active=withOwner;
  const operation={
    active:()=>active?owner:undefined,current:()=>active?lease:undefined,locked:()=>locked,
    ensure:vi.fn(async (eligible:()=>boolean)=>{
      if(!eligible())return;
      active=true;
      await Promise.resolve();
      return eligible()?owner:undefined;
    }),
  } as unknown as Parameters<typeof importExactAppSkpV2>[0];
  const report=vi.fn(),signal=new AbortController();
  const run=(current=()=>true,choose=()=>true)=>importExactAppSkpV2(operation,file(),"namespace",signal.signal,report,()=>true,current,choose);
  return {operation,lease,execute,run,signal,report};
}
beforeEach(()=>{invoke.mockReset();});

it("imports multiple certified parts into a fresh Rust document with one revision-zero execution",async()=>{
  invoke.mockResolvedValue(prepared);
  const f=fixture();
  await expect(f.run()).resolves.toBe(true);
  expect(invoke).toHaveBeenCalledTimes(1); expect(invoke).toHaveBeenCalledWith("cad_prepare_skp_v2",{bytes:[1,2,3],bodyId:"namespace"});
  expect(f.execute).toHaveBeenCalledTimes(1); expect(f.execute).toHaveBeenCalledWith(f.lease,prepared,f.signal.signal);
});

it("never applies a prepared batch after a user switches documents",async()=>{
  let current=true;
  invoke.mockImplementation(async()=>{current=false;return prepared;});
  const f=fixture(true);
  await expect(f.run(()=>current)).resolves.toBe(true);
  expect(f.execute).not.toHaveBeenCalled();
});

it("fails closed for invalid native responses and unsupported exact scenes",async()=>{
  invoke.mockResolvedValueOnce({type:"import_brep",archive:archive("a")});
  const f=fixture(true);
  await expect(f.run()).resolves.toBe(true);
  expect(f.execute).not.toHaveBeenCalled();
  invoke.mockRejectedValueOnce("Exact SKP import refused: unsupported");
  await expect(f.run()).resolves.toBe(true);
  expect(f.execute).not.toHaveBeenCalled();
});

it("preserves the ordinary SKP mesh entry on explicit certification refusal",async()=>{
  invoke.mockRejectedValue("Exact SKP import refused: unsupported");
  const f=fixture();
  await expect(f.run()).resolves.toBe(false);
  expect(f.execute).not.toHaveBeenCalled();
});

it("leaves reusable SKP groups on the ordinary importer when exact conversion is not chosen",async()=>{
  invoke.mockResolvedValue(prepared);
  const f=fixture(), choose=vi.fn(()=>false);
  await expect(f.run(()=>true,choose)).resolves.toBe(false);
  expect(choose).toHaveBeenCalledWith(2,true);
  expect(f.operation.ensure).not.toHaveBeenCalled();
  expect(f.execute).not.toHaveBeenCalled();
});

it("does not fall back to a mesh import when an exact-owned project declines conversion",async()=>{
  invoke.mockResolvedValue(prepared);
  const f=fixture(true), choose=vi.fn(()=>false);
  await expect(f.run(()=>true,choose)).resolves.toBe(true);
  expect(choose).toHaveBeenCalledWith(2,false);
  expect(f.execute).not.toHaveBeenCalled();
});
