import type { CadParsedDocument } from "./tomoCad";
import type { DxfReaderResponse,DxfReaderRequest } from "./dxfReader.worker";

// Takes ownership of the entire file buffer after the binary DWG check.
export async function readDxf(buffer: ArrayBuffer, signal: AbortSignal, auditMixed=false): Promise<CadParsedDocument> {
  signal.throwIfAborted();
  const worker = new Worker(new URL("./dxfReader.worker.ts", import.meta.url), { type: "module" });
  let timer: ReturnType<typeof setTimeout> | undefined;
  let abort: () => void = () => {};
  try {
    const doc = await new Promise<CadParsedDocument>((resolve, reject) => {
      abort = () => reject(signal.reason);
      signal.addEventListener("abort", abort);
      timer = setTimeout(() => reject(Error("DXF reader timed out")), 30000);
      worker.onerror = worker.onmessageerror = () => reject(Error("DXF reader failed"));
      worker.onmessage = ({ data }: MessageEvent<DxfReaderResponse>) => {
        if (data.ok) resolve(data.doc);
        else reject(Error(data.error));
      };
      const message:DxfReaderRequest=auditMixed?{buffer,auditMixed:true}:buffer;
      worker.postMessage(message, [buffer]);
    });
    // Structured clone creates ordinary objects. Preserve safe INSERT name lookup.
    Object.setPrototypeOf(doc.blocks, null);
    return doc;
  } finally {
    clearTimeout(timer);
    signal.removeEventListener("abort", abort);
    worker.terminate();
  }
}
