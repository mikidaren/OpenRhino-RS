import type { DrawingSheetReadout } from "./drawingSheetReadout";

export type DrawingSheetWorkerRequest={kind:"review-drawing-sheet"; bytes:ArrayBuffer};
export type DrawingSheetWorkerReply=
  | {kind:"review-drawing-sheet-result"; result:DrawingSheetReadout|null}
  | {kind:"review-drawing-sheet-refused"};

type DrawingSheetWorker=Pick<Worker,"postMessage"|"terminate"|"onmessage"|"onerror"|"onmessageerror">;

/** Dedicated one-request local worker; input transfer has no application or network fallback. */
export function startDrawingSheetWorker(
  createWorker:()=>DrawingSheetWorker,
  bytes:ArrayBuffer,
  signal:AbortSignal,
  timeoutMs=30_000,
):Promise<DrawingSheetReadout|null> {
  if(signal.aborted || !bytes.byteLength) return Promise.resolve(null);
  return new Promise(resolve=>{
    let worker:DrawingSheetWorker;
    try { worker=createWorker(); }
    catch { resolve(null);return; }
    let finished=false;
    const finish=(result:DrawingSheetReadout|null)=>{
      if(finished) return;
      finished=true;
      clearTimeout(timer);
      signal.removeEventListener("abort",abort);
      worker.onmessage=worker.onerror=worker.onmessageerror=null;
      worker.terminate();
      resolve(result);
    };
    const abort=()=>finish(null);
    const timer=setTimeout(abort,timeoutMs);
    signal.addEventListener("abort",abort,{once:true});
    worker.onerror=abort;
    worker.onmessageerror=abort;
    worker.onmessage=(message:MessageEvent<DrawingSheetWorkerReply>)=>{
      const data=message.data;
      finish(!signal.aborted && data?.kind==="review-drawing-sheet-result" ? data.result : null);
    };
    if(signal.aborted) { abort();return; }
    try { worker.postMessage({kind:"review-drawing-sheet",bytes} satisfies DrawingSheetWorkerRequest,[bytes]); }
    catch { abort(); }
  });
}
