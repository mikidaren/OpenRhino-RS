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
  signal.throwIfAborted();
  const worker = new Worker(new URL("./skpReader.worker.ts", import.meta.url), { type: "module" });
  let timer: ReturnType<typeof setTimeout> | undefined;
  let abort: () => void = () => {};
  try {
    const response = await new Promise<SkpReaderResponse>((resolve, reject) => {
      abort = () => reject(signal.reason);
      signal.addEventListener("abort", abort);
      timer = setTimeout(() => reject(Error("SKP reader timed out")), 30000);
      worker.onerror = worker.onmessageerror = () => reject(Error("SKP reader failed"));
      worker.onmessage = ({ data }: MessageEvent<SkpReaderResponse>) => resolve(data);
      worker.postMessage({ buffer, options }, [buffer]);
    });
    if (!response.ok) {
      throw Error(response.error || "SKP reader failed");
    }
    const { meshes, curves, skipped, warnings } = response.result;
    if (!meshes.length && !curves.length) {
      const detail = skipped[0]?.reason || warnings[0] || "Check that the file contains visible faces or edges.";
      throw Error(`No importable SketchUp geometry. ${detail}`);
    }
    return response.result;
  } finally {
    clearTimeout(timer);
    signal.removeEventListener("abort", abort);
    worker.terminate();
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
