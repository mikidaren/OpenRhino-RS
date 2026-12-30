import type { CadParsedDocument } from "./tomoCad";
import type { DxfReaderResponse,DxfReaderRequest } from "./dxfReader.worker";

// Takes ownership of the entire file buffer after the binary DWG check.
export async function readDxf(buffer: ArrayBuffer, signal: AbortSignal, auditMixed=false): Promise<CadParsedDocument> {
  if (!signal) throw Error("AbortSignal is required");
  signal.throwIfAborted();
  const worker = new Worker(new URL("./dxfReader.worker.ts", import.meta.url), { type: "module" });
  let timer: ReturnType<typeof setTimeout> | undefined;
  let abort: () => void = () => {};
  try {
    const doc = await new Promise<CadParsedDocument>((resolve, reject) => {
      abort = () => reject(signal.reason ?? new DOMException("Aborted", "AbortError"));
      signal.addEventListener("abort", abort);
      timer = setTimeout(() => reject(Error("DXF reader timed out")), 30000);
      worker.onerror = worker.onmessageerror = () => reject(Error("DXF reader failed"));
      worker.onmessage = (event: MessageEvent<DxfReaderResponse>) => {
        const data = event?.data as DxfReaderResponse | undefined;
        if (!data || typeof data !== "object") { reject(Error("DXF reader failed")); return; }
        if (data.ok) resolve(data.doc);
        else reject(Error(data.error ?? "DXF reader failed"));
      };
      const message:DxfReaderRequest=auditMixed?{buffer,auditMixed:true}:buffer;
      try {
        worker.postMessage(message, [buffer]);
      } catch (err) {
        reject(err instanceof Error ? err : Error("DXF reader failed"));
      }
    });
    // Structured clone creates ordinary objects. Preserve safe INSERT name lookup.
    if (doc && doc.blocks) Object.setPrototypeOf(doc.blocks, null);
    return doc;
  } finally {
    clearTimeout(timer);
    signal.removeEventListener("abort", abort);
    worker.terminate();
  }
}
