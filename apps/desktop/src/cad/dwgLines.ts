import type { CadParsedDocument } from "./tomoCad";

// A community proof build must opt in AND supply the
// audited same-origin assets. Never fall back to a service or the mesh path.
let busy = false;
export async function previewDwgLines(buffer: ArrayBuffer, signal: AbortSignal, partial2010=false): Promise<CadParsedDocument> {
  if ((partial2010 ? import.meta.env.VITE_COMMUNITY_DWG_2010 : import.meta.env.VITE_COMMUNITY_DWG_LINES) !== "1") throw Error("DWG lines pilot disabled");
  signal.throwIfAborted();
  if (busy) throw Error("DWG reader busy");
  if (!(buffer instanceof ArrayBuffer) || buffer.byteLength < 128 || buffer.byteLength > 2 * 1024 * 1024 ||
      new TextDecoder().decode(new Uint8Array(buffer, 0, 6)) !== (partial2010 ? "AC1024" : "AC1032"))
    throw Error("Expected compatible DWG up to 2 MiB");
  const worker = partial2010
    ? new Worker(new URL("./dwg2010.worker.ts", import.meta.url), { type: "module" })
    : new Worker(new URL("./dwgLines.worker.ts", import.meta.url), { type: "module" });
  busy = true;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let abort = () => {};
  try {
    const doc = await new Promise<CadParsedDocument>((resolve, reject) => {
      let sent = false;
      abort = () => reject(signal.reason);
      signal.addEventListener("abort", abort, { once: true });
      timer = setTimeout(() => reject(Error("DWG reader timed out")), 30000);
      worker.onerror = worker.onmessageerror = () => reject(Error("DWG worker failed"));
      worker.onmessage = ({data}) => {
        if (signal.aborted) return abort();
        if (data?.ready === true && !sent) {
          sent = true;
          try { worker.postMessage(buffer, [buffer]); } catch (e) { reject(e); }
        } else if (sent && data?.doc?.entities?.length && data.doc.blocks) resolve(data.doc);
        else reject(Error(data?.error || "DWG reader returned no model"));
      };
    });
    signal.throwIfAborted();
    Object.setPrototypeOf(doc.blocks, null);
    return doc;
  } finally {
    worker.onmessage = null;
    clearTimeout(timer);
    signal.removeEventListener("abort", abort);
    worker.terminate();
    busy = false;
  }
}
