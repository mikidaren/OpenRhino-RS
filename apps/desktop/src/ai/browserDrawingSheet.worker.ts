import { readPairedDrawing } from "./paired-drawing-evidence/read-paired-drawing.mjs";
import { projectPairedDrawingSheet } from "./projectPairedDrawingSheet";
import type { DrawingSheetWorkerRequest, DrawingSheetWorkerReply } from "./drawingSheetTransport";

const post=(result:DrawingSheetWorkerReply)=>self.postMessage(result);
self.onmessage=async(event:MessageEvent<DrawingSheetWorkerRequest>)=>{
  const data=event.data;
  if (data?.kind!=="review-drawing-sheet" || !(data.bytes instanceof ArrayBuffer)) {
    post({kind:"review-drawing-sheet-refused"});
    return;
  }
  try {
    // The host may synchronously terminate this short-lived worker on abort.
    const report=await readPairedDrawing(data.bytes,new AbortController().signal);
    post({kind:"review-drawing-sheet-result",result:report ? projectPairedDrawingSheet(report) : null});
  } catch {
    post({kind:"review-drawing-sheet-refused"});
  }
};
