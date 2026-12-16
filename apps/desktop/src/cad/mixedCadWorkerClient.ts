import type { CadSceneImportResult } from "./tomoCad";
import { createMixedContourPreviewLease } from "./mixedContourPreviewLease";
import { sameMixedCadView, type MixedCadPayload, type MixedCadResult, type MixedCadReviewInput,
  type MixedCadView, type MixedCadWorkerCommand, type MixedCadWorkerReply, type MixedCadWorkerRequest,
  type MixedCadWorkerRequestMeta } from "./mixedCadWorkerProtocol";

type Options = {
  signal:AbortSignal;
  sourceRevision:number;
  /** Synchronous host fence for the exact current file and document lease. */
  isCurrent:()=>boolean;
};
type Pending = {
  op:MixedCadWorkerCommand;
  draftRevision:number;
  fail:(error:unknown)=>void;
  complete:(value:unknown)=>void;
  timeout:ReturnType<typeof setTimeout>;
};
const stale=()=>new DOMException("Mixed CAD source or draft is no longer current","AbortError");

/** Takes ownership of the caller's file buffer; only this worker parses it.
 * No application route is implicitly registered here. */
export function startMixedCadWorker(buffer:ArrayBuffer,options:Options) {
  options.signal.throwIfAborted();
  if (!options.isCurrent()) throw stale();
  if (!Number.isSafeInteger(options.sourceRevision) || options.sourceRevision<0) throw Error("CAD_MIXED_SOURCE_REVISION");
  const documentLease=crypto.randomUUID();
  const worker=new Worker(new URL("./mixedCadCalibration.worker.ts",import.meta.url),{type:"module"});
  let requestId=0,draftRevision=0,closed=false;
  let reviewSequence=0, activeReceipt:string|undefined;
  let contourPreview:ReturnType<typeof createMixedContourPreviewLease>|undefined;
  const pending=new Map<number,Pending>();

  function remove(id:number){
    const task=pending.get(id);
    if (task) { pending.delete(id); clearTimeout(task.timeout); }
    return task;
  }
  function close(error:unknown=stale()){
    if (closed) return;
    closed=true;
    contourPreview?.clear();
    options.signal.removeEventListener("abort",onAbort);
    worker.onmessage=worker.onerror=worker.onmessageerror=null;
    worker.terminate();
    for(const id of pending.keys()) remove(id)?.fail(error);
  }
  const onAbort=()=>close(options.signal.reason ?? stale());
  const current=()=>!closed && !options.signal.aborted && options.isCurrent();
  const check=(revision?:number)=>{
    if (!current() || (revision!==undefined && revision!==draftRevision)) throw stale();
  };

  options.signal.addEventListener("abort",onAbort,{once:true});
  if (options.signal.aborted) onAbort();
  worker.onerror=worker.onmessageerror=()=>close(Error("CAD_MIXED_WORKER"));
  worker.onmessage=({data}:MessageEvent<MixedCadWorkerReply>)=>{
    if (!data || data.documentLease!==documentLease || data.sourceRevision!==options.sourceRevision) return;
    const expected=pending.get(data.requestId);
    if (!expected || expected.op!==data.op || expected.draftRevision!==data.draftRevision) return;
    if (!current()) { close(); return; }
    const task=remove(data.requestId)!;
    if (data.op!=="prepare" && data.draftRevision!==draftRevision) task.fail(stale());
    else if (data.ok) task.complete(data.value);
    else task.fail(Error(data.reason));
  };

  function send<K extends MixedCadWorkerCommand>(op:K,payload:MixedCadPayload<K>,transfer:Transferable[]=[],
    track?:(meta:MixedCadWorkerRequestMeta)=>boolean):Promise<MixedCadResult<K>> {
    if (!current()) { close(); return Promise.reject(stale()); }
    const meta:MixedCadWorkerRequestMeta={documentLease,sourceRevision:options.sourceRevision,requestId:++requestId,draftRevision};
    if(track && !track(meta)) return Promise.reject(stale());
    return new Promise<MixedCadResult<K>>((resolve,fail)=>{
      const task:Pending={op,draftRevision,fail,complete:value=>resolve(value as MixedCadResult<K>),
        timeout:setTimeout(()=>close(Error("CAD_MIXED_WORKER_TIMEOUT")),30000)};
      pending.set(meta.requestId,task);
      try {worker.postMessage({...meta,op,payload} as MixedCadWorkerRequest,transfer);}
      catch (error) {close(error);}
    }).then(value=>{ check(op==="prepare" ? undefined : meta.draftRevision); return value; });
  }

  const intake=send("prepare",{buffer},[buffer]);
  const standardDocument=intake.then(({ordinary})=>{
    check();
    Object.setPrototypeOf(ordinary.blocks,null);
    return ordinary;
  });
  const ready=intake.then(({eligibility})=>{check(); return eligibility;});
  // The host can feature-probe only one branch. Don't leak the other rejected
  // projection as an unhandled promise; both still reject if awaited.
  void standardDocument.catch(()=>{});
  void ready.catch(()=>{});
  // isCurrent() is the App's live file/document session, revision, marker
  // and graph fence. The opaque identity is local to this exact Worker
  // attachment; it must never be sent or saved.
  const contourDocument={};
  const contourLease=createMixedContourPreviewLease(()=>current()&&activeReceipt ? {
    document:contourDocument,documentRevision:options.sourceRevision,documentLease,
    sourceRevision:options.sourceRevision,draftRevision,reviewReceipt:activeReceipt,
  }:null);
  contourPreview=contourLease;
  const canPreviewContours=(reviewReceipt:string)=>current() && activeReceipt===reviewReceipt;
  let viewSequence=0, previewedView:MixedCadView|undefined;
  function invalidateDraft(){
    draftRevision++;
    activeReceipt=undefined;
    contourLease.clear();
    for(const [id,task] of pending) if (task.op!=="prepare") remove(id)?.fail(stale());
    if (current()) void send("invalidate",{}).catch(()=>{});
  }

  async function pickCurrent(view:MixedCadView, target:{x:number;y:number}|{slot:number;end:0|1}){
    const snapshot={...view}, sequence=viewSequence;
    if (!sameMixedCadView(previewedView,snapshot)) throw stale();
    const picked=await send("pick",{view:snapshot,...target});
    check();
    if (sequence!==viewSequence || !sameMixedCadView(previewedView,snapshot)) throw stale();
    return picked;
  }

  return {
    standardDocument,ready,invalidateDraft,
    close:()=>close(),
    async preview(view:MixedCadView){
      const snapshot={...view}, sequence=++viewSequence;
      previewedView=undefined;
      const result=await send("preview",{view:snapshot});
      check();
      if (sequence!==viewSequence) throw stale();
      previewedView=snapshot;
      return result;
    },
    pick:(view:MixedCadView,x:number,y:number)=>pickCurrent(view,{x,y}),
    pickNamed:(view:MixedCadView,slot:number,end:0|1)=>pickCurrent(view,{slot,end}),
    async review(input:MixedCadReviewInput){
      const seq=++reviewSequence;
      activeReceipt=undefined;
      contourLease.clear();
      const result=await send("review",{input});
      check();
      if (seq!==reviewSequence) throw stale();
      activeReceipt=result.receipt;
      return result;
    },
    canPreviewContours,
    async previewContours(reviewReceipt:string){
      if(!canPreviewContours(reviewReceipt)) throw stale();
      const revision=draftRevision, sequence=reviewSequence;
      const tracked:{ticket?:NonNullable<ReturnType<typeof contourLease.begin>>}={};
      const result=await send("contours",{reviewReceipt},[],meta=>{
        const ticket=contourLease.begin(meta.requestId);
        if(!ticket) return false;
        tracked.ticket=ticket;
        return true;
      });
      check(revision);
      const ticket=tracked.ticket;
      if(sequence!==reviewSequence || !canPreviewContours(reviewReceipt) || !ticket) throw stale();
      if(!result || typeof result.reviewReceipt!=="string") return false;
      // send already verifies the actual Worker transport metadata. The
      // returned receipt is still obtained from the Worker, not presumed.
      return contourLease.accept(ticket,{...ticket.key,reviewReceipt:result.reviewReceipt,value:result.evidence});
    },
    readContourPreview(reviewReceipt:string){
      // Reading invalidates a stale host snapshot, even without a reply.
      const shown=contourLease.read();
      return canPreviewContours(reviewReceipt) ? shown : null;
    },
    chooseContourPreview(reviewReceipt:string,id:string|null){
      return canPreviewContours(reviewReceipt) && contourLease.choose(id);
    },
    closeContourPreview(reviewReceipt:string){
      if(activeReceipt===reviewReceipt) contourLease.clear();
    },
    /** Consume once. No async gap between the final lease check and commit.
     * A successful host commit may close/abort its own import synchronously. */
    async adopt(receipt:string,apply:(result:CadSceneImportResult)=>boolean){
      if (receipt!==activeReceipt || !current()) throw stale();
      const revision=draftRevision, sequence=reviewSequence;
      activeReceipt=undefined;
      contourLease.clear();
      const result=await send("adopt",{receipt});
      check(revision);
      if (sequence!==reviewSequence) throw stale();
      return apply(result);
    },
  };
}
export type MixedCadWorkerSession = ReturnType<typeof startMixedCadWorker>;
