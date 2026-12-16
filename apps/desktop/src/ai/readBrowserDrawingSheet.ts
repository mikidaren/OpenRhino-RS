import { startDrawingSheetWorker } from "./drawingSheetTransport";

export const readBrowserDrawingSheet=(bytes:ArrayBuffer,signal:AbortSignal)=>
  startDrawingSheetWorker(()=>new Worker(new URL("./browserDrawingSheet.worker.ts",import.meta.url),{type:"module"}),bytes,signal);
