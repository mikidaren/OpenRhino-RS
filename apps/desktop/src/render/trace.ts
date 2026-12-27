export type TraceInput = {
  url: string;
  grading: Float32Array;
  vertices: Float32Array;
  tiles: Float32Array;
  atlas: Uint8Array;
  sky: Uint8Array;
  stride: number;
  params: Float32Array;
  width: number;
  height: number;
};

// A job owns a snapshot. Model edits and camera navigation can continue during export.
export async function tracePng(input: TraceInput, signal: AbortSignal, progress: (percent: number) => void) {
  const { width, height } = input;
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d")!;
  const workers: Worker[] = [];
  // Every worker has its own WASM memory and BVH. Large models share a single worker.
  const count =
    input.vertices.byteLength > 16 * 1024 * 1024 ? 1 : Math.min(4, Math.max(1, navigator.hardwareConcurrency - 1));
  try {
    return await new Promise<Blob>((resolve, reject) => {
      signal.addEventListener("abort", () => reject(signal.reason), { once: true });
      let next = 0,
        done = 0;
      function dispatch(worker: Worker, init = false) {
        if (next >= height) return;
        const rows = Math.min(32, height - next);
        worker.postMessage({ input: init ? input : undefined, start: next, rows });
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
          context.putImageData(new ImageData(new Uint8ClampedArray(rgba.buffer), width, rows), 0, start);
          done += rows;
          progress(Math.floor((100 * done) / height));
          if (done === height) canvas.toBlob((blob) => (blob ? resolve(blob) : reject(Error("PNG"))));
          else dispatch(worker);
        };
        dispatch(worker, true);
      }
    });
  } finally {
    workers.forEach((worker) => worker.terminate());
  }
}
