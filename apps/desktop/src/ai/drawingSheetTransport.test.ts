import { expect,it,vi } from "vitest";
import { startDrawingSheetWorker } from "./drawingSheetTransport";
import type { DrawingSheetWorkerReply } from "./drawingSheetTransport";
import type { DrawingSheetReadout } from "./drawingSheetReadout";

function channel(){
  return {
    onmessage:null as ((event:MessageEvent<DrawingSheetWorkerReply>)=>void)|null,
    onerror:null as OnErrorEventHandler,
    onmessageerror:null as ((event:MessageEvent)=>void)|null,
    terminate:vi.fn(),
    postMessage:vi.fn(),
  };
}
const synthetic:DrawingSheetReadout={regions:[],units:{kind:"missing"},pairing:{kind:"missing"},height:{kind:"missing"}};
it("transfers the one exact byte buffer into the private worker",async()=>{
  const worker=channel();
  const bytes=new ArrayBuffer(24);
  const work=startDrawingSheetWorker(()=>worker,bytes,new AbortController().signal);
  expect(worker.postMessage).toHaveBeenCalledOnce();
  expect(worker.postMessage).toHaveBeenCalledWith({kind:"review-drawing-sheet",bytes},[bytes]);
  worker.onmessage?.(new MessageEvent("message",{data:{kind:"review-drawing-sheet-result",result:synthetic}}));
  expect(await work).toEqual(synthetic);
  expect(worker.terminate).toHaveBeenCalledOnce();
});
it("aborts and disposes; a late reply cannot overwrite refusal",async()=>{
  const worker=channel();
  const caller=new AbortController();
  const work=startDrawingSheetWorker(()=>worker,new ArrayBuffer(4),caller.signal);
  const late=worker.onmessage;
  caller.abort();
  late?.(new MessageEvent("message",{data:{kind:"review-drawing-sheet-result",result:synthetic}}));
  expect(await work).toBeNull();
  expect(worker.terminate).toHaveBeenCalledOnce();
});
it("refuses unsupported Worker, deadline or constructor/transfer failure without fallback",async()=>{
  const signal=new AbortController().signal;
  const worker=channel();
  expect(await startDrawingSheetWorker(()=>worker,new ArrayBuffer(4),signal,0)).toBeNull();
  expect(await startDrawingSheetWorker(()=>{throw Error("unsupported");},new ArrayBuffer(4),signal)).toBeNull();
  const transferFailure=channel();
  transferFailure.postMessage.mockImplementation(()=>{throw Error("detached");});
  expect(await startDrawingSheetWorker(()=>transferFailure,new ArrayBuffer(4),signal)).toBeNull();
  expect(transferFailure.terminate).toHaveBeenCalledOnce();
});
