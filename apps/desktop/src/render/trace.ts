import { NativeTrace } from "./nativeTrace";
import { detailLayers } from "../materials/detailLayers";
import { inkedPng, type EdgeInput } from "./edgeOverlay";
export type TraceInput = EdgeInput & {
  url: string;
  grading: Float32Array;
  fixtures: Float32Array;
  vertices: Float32Array;
  tiles: Float32Array;
  emission: Float32Array;
  atlas: Uint8Array;
  assetBase: number;
  sky: Uint8Array;
  stride: number;
  params: Float32Array;
  width: number;
  height: number;
};

// A job owns a snapshot. Model edits and camera navigation can continue during export.
export async function tracePng(
  input: TraceInput,
  signal: AbortSignal,
  progress: (percent: number) => void,
  options: { session?: NativeTrace; spp: number; denoise: boolean; transparent: boolean; preview: HTMLCanvasElement },
) {
  const { width, height } = input;
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d")!;
  const { spp, denoise, preview } = options;
  const scale = Math.min(1, 640 / Math.max(width, height));
  preview.width = Math.max(1, Math.round(width * scale));
  preview.height = Math.max(1, Math.round(height * scale));
  const thumb = preview.getContext("2d")!;
  let done = 0;
  function paint(start: number, rows: number, rgba: Uint8Array<ArrayBuffer>) {
    context.putImageData(new ImageData(new Uint8ClampedArray(rgba.buffer, rgba.byteOffset, rgba.byteLength), width, rows), 0, start);
    const y = Math.round((start * preview.height) / height);
    const end = Math.round(((start + rows) * preview.height) / height);
    thumb.drawImage(canvas, 0, start, width, rows, 0, y, preview.width, Math.max(1, end - y));
    done += rows;
    progress(Math.floor((100 * done) / height));
  }
  const session = options.session ?? new NativeTrace();
  try {
    const lines = await session.run(input, options, signal, paint);
    if (lines) {
      const blob = await new Promise<Blob>((resolve, reject) =>
        canvas.toBlob(b => b ? resolve(b) : reject(Error("PNG"))));
      return inkedPng(blob, input, signal, lines);
    }
  } finally {
    if (!options.session) await session.close();
  }
  done = 0;
  const workers: Worker[] = [];
  const detail = input.params[28] ? undefined : await detailLayers(input.tiles);
  signal.throwIfAborted();
  // Every worker has its own WASM memory and BVH. Large models share a single worker.
  const count =
    input.vertices.byteLength > 16 * 1024 * 1024
      ? 1
      : Math.min(4, Math.max(1, navigator.hardwareConcurrency - 1));
  let onAbort: (() => void) | undefined;
  try {
    const blob = await new Promise<Blob>((resolve, reject) => {
      onAbort = () => reject(signal.reason);
      signal.addEventListener("abort", onAbort, { once: true });
      let next = 0;
      function dispatch(worker: Worker, init = false) {
        if (next >= height) return;
        const rows = Math.min(Math.max(8, Math.min(32, Math.floor(2097152 / (width * spp)))), height - next);
        worker.postMessage({
          input: init ? { ...input, edges: undefined } : undefined,
          detail: init ? detail : undefined,
          start: next,
          rows,
          spp,
          denoise,
          transparent: options.transparent,
        });
        next += rows;
      }
      for (let i = 0; i < count && next < height; i++) {
        const worker = new Worker(new URL("./trace.worker.ts", import.meta.url), { type: "module" });
        workers.push(worker);
        worker.onerror = (e) => reject(Error(e.message));
        worker.onmessage = ({ data }) => {
          if (data.error) {
            reject(Error(data.error));
            return;
          }
          const { rgba, start, rows } = data;
          paint(start, rows, rgba);
          if (done === height) canvas.toBlob((blob) => (blob ? resolve(blob) : reject(Error("PNG"))));
          else dispatch(worker);
        };
        dispatch(worker, true);
      }
    });
    return inkedPng(blob, input, signal);
  } finally {
    if (onAbort) signal.removeEventListener("abort", onAbort);
    workers.forEach((worker) => worker.terminate());
  }
}
