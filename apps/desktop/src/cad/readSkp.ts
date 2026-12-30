import type {
  SkpExportInput,
  SkpExportOptions,
  SkpImportOptions,
  SkpSceneImportResult,
} from "./skpExchange";
import type { SkpReaderResponse } from "./skpReader.worker";

// Takes ownership of the entire file buffer (transferred to the worker).
// Mirrors readDxf.ts: 30s timeout, AbortSignal support, worker terminated
// in `finally`.
export async function readSkp(
  buffer: ArrayBuffer,
  signal: AbortSignal,
  options?: SkpImportOptions,
): Promise<SkpSceneImportResult> {
  if (!(buffer instanceof ArrayBuffer) || buffer.byteLength === 0) {
    throw new Error("SKP reader: empty or invalid file buffer.");
  }
  signal.throwIfAborted();
  let worker: Worker | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let abort: (() => void) | undefined;
  try {
    worker = new Worker(new URL("./skpReader.worker.ts", import.meta.url), { type: "module" });
    const response = await new Promise<SkpReaderResponse>((resolve, reject) => {
      abort = () => reject(signal.reason instanceof Error ? signal.reason : new Error("SKP import aborted."));
      signal.addEventListener("abort", abort, { once: true });
      timer = setTimeout(() => reject(new Error("SKP reader timed out")), 30000);
      worker!.onerror = (e) => reject(new Error(`SKP reader failed: ${e?.message ?? ""}`.trim()));
      worker!.onmessageerror = () => reject(new Error("SKP reader failed: malformed message."));
      worker!.onmessage = ({ data }: MessageEvent<SkpReaderResponse>) => resolve(data);
      worker!.postMessage({ buffer, options }, [buffer]);
    });
    if (!response || typeof response !== "object") {
      throw new Error("SKP reader: malformed worker response.");
    }
    if (!response.ok) {
      throw new Error(response.error || "SKP reader failed");
    }
    if (!response.result || !Array.isArray(response.result.meshes) || !Array.isArray(response.result.curves)) {
      throw new Error("SKP reader: malformed worker result.");
    }
    const { meshes, curves, skipped, warnings } = response.result;
    if (!meshes.length && !curves.length) {
      const detail = skipped?.[0]?.reason || warnings?.[0] || "Check that the file contains visible faces or edges.";
      throw new Error(`No importable SketchUp geometry. ${detail}`);
    }
    return response.result;
  } finally {
    if (timer) clearTimeout(timer);
    if (abort) signal.removeEventListener("abort", abort);
    worker?.terminate();
  }
}

/**
 * Lazy export entry point: openskp is pulled in only through this dynamic
 * import, so it never lands in the main `index-*.js` chunk. All types above
 * are `import type` and erased at build time.
 */
export async function exportSceneToSkpLazy(
  input: SkpExportInput,
  options?: SkpExportOptions,
): Promise<Uint8Array> {
  const { exportSceneToSkp } = await import("./skpExchange");
  return exportSceneToSkp(input, options);
}