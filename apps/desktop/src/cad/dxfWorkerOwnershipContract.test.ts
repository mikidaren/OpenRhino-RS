import { afterEach, expect, it, vi } from "vitest";
import { decodeDxfImport } from "./decodeDxfImport";
import { prepareMixedCadCalibrationSource } from "./mixedCadCalibrationSource";
import { readDxf } from "./readDxf";
import { parseDxfText } from "./tomoCad";
import fixture from "./fixtures/calibration-line-arc-text.dxf?raw";

const encode = () => new TextEncoder().encode(fixture);
class QueuedReader {
  static last:QueuedReader;
  constructor(){ QueuedReader.last=this; }
  onmessage?: (event:{data:unknown})=>void;
  terminate=vi.fn();
  owned: ArrayBuffer|undefined;
  postMessage=vi.fn((buffer:ArrayBuffer,transfer:Transferable[])=>{
    this.owned=structuredClone(buffer,{transfer});
  });
  complete(){
    const doc=parseDxfText(decodeDxfImport(new Uint8Array(this.owned!)));
    this.onmessage?.({data:{ok:true,doc:structuredClone(doc)}});
  }
}
afterEach(()=>vi.unstubAllGlobals());

type Session = { document:object; source:number; revision:number; requestId:number; signal:AbortSignal };
/** Test-only publication fence; neither readDxf nor the mixed adapter is changed. */
async function publishCurrent<T>(pending:Promise<T>, request:Session, readCurrent:()=>Session, publish:(reply:T)=>void){
  const reply=await pending, current=readCurrent();
  if (request.signal.aborted || request.document!==current.document ||
      request.source!==current.source || request.revision!==current.revision || request.requestId!==current.requestId) return false;
  publish(reply);
  return true;
}

it("transfers one file read and checks the lease after a resolved worker reply, before publishing",async()=>{
  vi.stubGlobal("Worker",QueuedReader);
  const controller=new AbortController();
  const request={document:{},source:1,revision:1,requestId:1,signal:controller.signal};
  const readOnce=vi.fn(async()=>encode().buffer);
  const original=await readOnce();
  const pending=readDxf(original,request.signal);
  const publish=vi.fn();
  const forwarded=publishCurrent(pending,request,()=>request,publish);
  expect(readOnce).toHaveBeenCalledTimes(1);
  expect(QueuedReader.last.postMessage).toHaveBeenCalledTimes(1);
  expect(original.byteLength).toBe(0);
  expect(QueuedReader.last.owned?.byteLength).toBe(encode().byteLength);
  QueuedReader.last.complete(); // one result already resolved; an abort can't retract that Promise
  controller.abort(); // host has not yet resumed across await
  expect((await pending).entityCount).toBe(3);
  await expect(forwarded).resolves.toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(QueuedReader.last.terminate).toHaveBeenCalledOnce();
});

it.each(["file","document","revision","requestId"] as const)("ignores a late reply after changing %s, and accepts the next one",async(which)=>{
  const request={document:{},source:1,revision:1,requestId:1,signal:new AbortController().signal};
  const changed:Session=which==="file" ? {...request,source:2} :
    which==="document" ? {...request,document:{}} : which==="revision" ? {...request,revision:2} : {...request,requestId:2};
  let current:Session=request;
  let deliver=(reply:{lineCount:number})=>{ void reply; };
  const posted=new Promise<{lineCount:number}>(resolve=>{deliver=resolve;});
  const publish=vi.fn();
  const older=publishCurrent(posted,request,()=>current,publish);
  current=changed;
  deliver({lineCount:1});
  await expect(older).resolves.toBe(false);
  expect(publish).not.toHaveBeenCalled();
  await expect(publishCurrent(Promise.resolve({lineCount:2}),changed,()=>current,publish)).resolves.toBe(true);
  expect(publish.mock.calls).toEqual([[{lineCount:2}]]);
});

it("does not clone raw source identity across the worker boundary; reissues witnesses from worker-local records",async()=>{
  const outer=encode().buffer;
  const owned=structuredClone(outer,{transfer:[outer]});
  expect(outer.byteLength).toBe(0);
  const local=await prepareMixedCadCalibrationSource(new Uint8Array(owned));
  const a=local.lineEndpoint(2,0)!, b=local.lineEndpoint(2,1)!;
  const draft={source:local.source,endpoints:[a,b] as const,mode:{kind:"preserve-source-origin" as const},
    known:{unit:"m" as const,value:6,confirmedByUser:true as const,
      basis:"verified-specification" as const,reference:"Synthetic mixed worker fixture"}};
  expect(()=>local.stage(structuredClone(draft),["WITNESS","CURVES","NOTES"])).toThrow("CAD_MIXED_SCOPE");
  const received=structuredClone({picked:[[2,0],[2,1]] as const});
  const endpoints=received.picked.map(([ordinal,side])=>local.lineEndpoint(ordinal,side));
  expect(local.stage({...draft,endpoints:[endpoints[0]!,endpoints[1]!]},["WITNESS","CURVES","NOTES"]).result.stats)
    .toMatchObject({curves:2,annotations:1,scaleApplied:.001});
});
