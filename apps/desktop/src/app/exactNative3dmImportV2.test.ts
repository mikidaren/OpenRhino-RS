import {expect,it,vi} from "vitest";
import {importExactNative3dmV2} from "./exactNative3dmImportV2";
const bytes=Uint8Array.from({length:40},(_,i)=>i===39?255:i);
const file=()=>new File([bytes],"native.3dm");
function fixture(){
  let live=true,revision=4;
  const dispatch=vi.fn(async()=>({kind:"published" as const,revision:5}));
  const owner={controller:{execute:dispatch}};
  const before={documentId:"doc",revision};
  const operation={active:()=>owner,current:()=>({documentId:"doc",revision}),ensure:vi.fn()} as unknown as Parameters<typeof importExactNative3dmV2>[0];
  const report=vi.fn(),current=()=>live;
  return {dispatch,owner,operation,report,before,stop:()=>{live=false;},advance:()=>{revision++;},
    run:(x:File=file())=>importExactNative3dmV2(operation,x,()=>true,current,report)};
}
it("sends source bytes through the same current Rust owner in a single typed edit",async()=>{
  const f=fixture();await f.run();
  expect(f.dispatch).toHaveBeenCalledTimes(1);
  expect(f.dispatch).toHaveBeenCalledWith(f.before,{type:"import_3dm_document",bytes:Array.from(bytes)});
  expect(f.report).toHaveBeenCalledWith("result",expect.stringContaining("published"));
});
it("does not dispatch after a file-read race or advance a different revision",async()=>{
  for(const mutation of ["stop","advance"] as const){
    const f=fixture(),x=file();
    vi.spyOn(x,"arrayBuffer").mockImplementation(async()=>{f[mutation]();return bytes.buffer;});
    await f.run(x);expect(f.dispatch).not.toHaveBeenCalled();
  }
});
it.each([
  [0,"Exact Rhino .3dm: the selected file is empty."],
  [39,"Exact Rhino .3dm: the selected file is too short to import (minimum 40 bytes)."],
  [32*1024*1024+1,"Exact Rhino .3dm: the selected file exceeds the 32 MiB import limit."],
] as const)("explains a %i-byte refusal before reading bytes or accessing a session",async(size,message)=>{
  const f=fixture(),arrayBuffer=vi.fn(),active=vi.spyOn(f.operation,"active");
  await f.run({size,arrayBuffer} as unknown as File);
  expect(f.report.mock.calls).toEqual([["error",message]]);
  expect(arrayBuffer).not.toHaveBeenCalled();expect(active).not.toHaveBeenCalled();
  expect(f.operation.ensure).not.toHaveBeenCalled();expect(f.dispatch).not.toHaveBeenCalled();
});
it("keeps the exact 32 MiB ceiling inside the size gate",async()=>{
  const f=fixture(),arrayBuffer=vi.fn().mockRejectedValue(new Error("synthetic read refusal"));
  await f.run({size:32*1024*1024,arrayBuffer} as unknown as File);
  expect(arrayBuffer).toHaveBeenCalledTimes(1);
  expect(f.report.mock.calls).toEqual([["error","Exact Rhino .3dm: could not read the file."]]);
  expect(f.dispatch).not.toHaveBeenCalled();
});
