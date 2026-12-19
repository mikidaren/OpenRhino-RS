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
it("prechecks the numeric wire ceiling before allocating bytes",async()=>{
  const f=fixture(), arrayBuffer=vi.fn();
  await f.run({size:32*1024*1024+1,arrayBuffer} as unknown as File);
  expect(arrayBuffer).not.toHaveBeenCalled();expect(f.dispatch).not.toHaveBeenCalled();
});
