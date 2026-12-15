import {afterEach,expect,it,vi} from "vitest";
import {startMixedCadWorker} from "./mixedCadWorkerClient";
import type {MixedCadWorkerRequest} from "./mixedCadWorkerProtocol";
import {parseDxfText} from "./tomoCad";
import fixture from "./fixtures/calibration-line-arc-text.dxf?raw";

class QueuedWorker {
  static last:QueuedWorker;
  onmessage:((event:{data:unknown})=>void)|null=null;
  terminate=vi.fn();
  seen:MixedCadWorkerRequest[]=[];
  constructor(){QueuedWorker.last=this;}
  postMessage(request:MixedCadWorkerRequest,transfer:Transferable[]){
    this.seen.push(structuredClone(request,{transfer}));
  }
  answer(request:MixedCadWorkerRequest,value:unknown,override:Partial<MixedCadWorkerRequest>={}){
    const {op,documentLease,sourceRevision,requestId,draftRevision}={...request,...override};
    this.onmessage?.({data:{op,documentLease,sourceRevision,requestId,draftRevision,ok:true,value}});
  }
}
const start=async()=>{
  vi.stubGlobal("Worker",QueuedWorker);
  const aborter=new AbortController();
  let current=true;
  const buffer=new TextEncoder().encode(fixture).buffer;
  const session=startMixedCadWorker(buffer,{signal:aborter.signal,sourceRevision:14,isCurrent:()=>current});
  const worker=QueuedWorker.last;
  const request=worker.seen[0];
  expect(buffer.byteLength).toBe(0);
  expect(request.op).toBe("prepare");
  worker.answer(request,{ordinary:structuredClone(parseDxfText(fixture)),eligibility:{eligible:true,
    summary:{counts:{LINE:1,ARC:1,TEXT:1},layers:[],pageCount:1}}});
  await session.ready;
  return {aborter,worker,session,retire(){current=false;}};
};
const input={witnesses:["first","second"] as const,known:{unit:"m" as const,value:6,confirmedByUser:true as const,
  basis:"verified-specification" as const,reference:"fixture"},layerKeys:[1,2,3]};
const reviewed=(receipt:string)=>({receipt,counts:{LINE:1,ARC:1,TEXT:1},rawLength:6000,knownMetres:6,metresPerRawUnit:.001});
const last=(worker:QueuedWorker)=>worker.seen[worker.seen.length-1];
afterEach(()=>vi.unstubAllGlobals());

it("ignores wrong lease, source revision, op and request ID without consuming the pending request",async()=>{
  const {worker,session}=await start();
  const pending=session.review(input);
  const request=last(worker);
  worker.answer(request,reviewed("foreign-source"),{sourceRevision:9});
  worker.answer(request,reviewed("foreign-lease"),{documentLease:"wrong"});
  worker.answer(request,reviewed("foreign-op"),{op:"preview"});
  worker.answer(request,reviewed("foreign-request"),{requestId:123});
  worker.answer(request,reviewed("correct"));
  await expect(pending).resolves.toMatchObject({receipt:"correct"});
  session.close();
});

it("rejects already-resolved proof on a subsequent draft edit, and a delayed old reply cannot settle the new request",async()=>{
  const {worker,session}=await start();
  const old=session.review(input);
  const oldRequest=last(worker);
  worker.answer(oldRequest,reviewed("old"));
  session.invalidateDraft(); // Promise resolved; its caller has not resumed.
  await expect(old).rejects.toMatchObject({name:"AbortError"});
  const next=session.review(input);
  const nextRequest=last(worker);
  worker.answer(oldRequest,reviewed("stale"));
  worker.answer(nextRequest,reviewed("new"));
  await expect(next).resolves.toMatchObject({receipt:"new"});
  expect(nextRequest.draftRevision).toBe(oldRequest.draftRevision+1);
  session.close();
});

it("cannot invoke adoption after a file/document lease change, even when the worker replied first",async()=>{
  const {worker,session,retire}=await start();
  const reviewedRequest=session.review(input);
  worker.answer(last(worker),reviewed("current"));
  await reviewedRequest;
  const publish=vi.fn(()=>true);
  const adoption=session.adopt("current",publish);
  worker.answer(last(worker),{});
  retire();
  await expect(adoption).rejects.toMatchObject({name:"AbortError"});
  expect(publish).not.toHaveBeenCalled();
  session.close();
});

it("consumes one receipt and can return true even when the synchronous commit closes its source",async()=>{
  const {worker,session,aborter}=await start();
  const reviewedRequest=session.review(input);
  worker.answer(last(worker),reviewed("current"));
  await reviewedRequest;
  const adoption=session.adopt("current",()=>{aborter.abort();return true;});
  worker.answer(last(worker),{});
  await expect(adoption).resolves.toBe(true);
  await expect(session.adopt("current",()=>true)).rejects.toMatchObject({name:"AbortError"});
  expect(worker.terminate).toHaveBeenCalledOnce();
});

it("cannot adopt a response from a review superseded by a later same-revision request",async()=>{
  const {worker,session}=await start();
  const old=session.review(input), oldRequest=last(worker);
  const newest=session.review(input), newRequest=last(worker);
  worker.answer(oldRequest,reviewed("first"));
  worker.answer(newRequest,reviewed("second"));
  await expect(old).rejects.toMatchObject({name:"AbortError"});
  await expect(newest).resolves.toMatchObject({receipt:"second"});
  await expect(session.adopt("first",()=>true)).rejects.toMatchObject({name:"AbortError"});
  session.close();
});

it("does not enroll a stale CSS frame or accept a pick when resize/paging moves its marker",async()=>{
  const {worker,session}=await start();
  const old={page:0,width:600,height:280}, newest={...old,width:420};
  const frameA=session.preview(old), a=last(worker);
  const frameB=session.preview(newest), b=last(worker);
  const ready={segments:[],pageCount:1};
  await expect(session.pickNamed(old,0,0)).rejects.toMatchObject({name:"AbortError"});
  worker.answer(a,ready);
  worker.answer(b,ready);
  await expect(frameA).rejects.toMatchObject({name:"AbortError"});
  await expect(frameB).resolves.toEqual(ready);
  const pick=session.pick(newest,18,262), stalePick=last(worker);
  const pageC={...newest,page:1};
  const frameC=session.preview(pageC), c=last(worker);
  worker.answer(stalePick,{ok:true,witness:"old-marker"});
  worker.answer(c,ready);
  await expect(pick).rejects.toMatchObject({name:"AbortError"});
  await frameC;
  await expect(session.pick(newest,18,262)).rejects.toMatchObject({name:"AbortError"});
  const current=session.pickNamed(pageC,0,0);
  worker.answer(last(worker),{ok:true,witness:"current-marker"});
  await expect(current).resolves.toMatchObject({witness:"current-marker"});
  session.close();
});
