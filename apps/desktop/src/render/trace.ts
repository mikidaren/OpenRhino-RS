import { regionPixels, type Region } from "./Region";
import { responseRevision } from "../materials/detailSettings";
import { NativeTrace, sameGeometry } from "./nativeTrace";
import { detailLayers } from "../materials/detailLayers";
import { inkedPng, type EdgeInput } from "./edgeOverlay";
export type TraceInput = EdgeInput & {
  url: string;
  grading: Float32Array;
  shadowsEnabled?:boolean;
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

// One interactive preview owns its workers. Release the snapshot after idle,
// document changes or cancellation. The worker never receives the base PNG.
export class PreviewSession extends NativeTrace {
  workers: Worker[] = [];
  skyByWorker = new WeakMap<Worker, Uint8Array>();
  prior?: TraceInput;
  private revision = responseRevision();
  private idle?: number;
  async begin(input: TraceInput) {
    clearTimeout(this.idle);
    if (
      this.revision !== responseRevision() ||
      (this.prior && !sameGeometry(this.prior, input))
    ) {
      await this.close();
      this.revision = responseRevision();
    }
  }
  release() {
    for (const worker of this.workers) worker.onmessage = worker.onerror = null;
    this.idle = window.setTimeout(() => void this.close(), 90000);
  }
  async close() {
    clearTimeout(this.idle);
    this.workers.splice(0).forEach((worker) => worker.terminate());
    this.prior = undefined;
    await super.close();
  }
}

// A job owns a snapshot. Model edits and camera navigation can continue during export.
export async function tracePng(
  input: TraceInput,
  signal: AbortSignal,
  progress: (percent: number) => void,
  options: {
    patch?: { region: Region; base: Blob };
    session?: NativeTrace;
    spp: number;
    denoise: boolean;
    transparent: boolean;
    preview: HTMLCanvasElement;
  },
) {
  const { width, height } = input;
  const patch = options.patch;
  const {
    x,
    y: top,
    w,
    h,
  } = patch ? regionPixels(patch.region, width, height) : { x: 0, y: 0, w: width, h: height };
  if (!Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0) {
    throw Error("Invalid render region");
  }
  const frame = patch
    ? { ...input, height: h, params: new Float32Array([...input.params, x, top, w, h]) }
    : input;
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d")!;
  const { spp, denoise, preview } = options;
  const scale = Math.min(1, 640 / Math.max(width, height));
  preview.width = Math.max(1, Math.round(width * scale));
  preview.height = Math.max(1, Math.round(height * scale));
  const thumb = preview.getContext("2d")!;
  let cache = options.session instanceof PreviewSession ? options.session : undefined;
  await cache?.begin(input);
  const base = patch && (await createImageBitmap(patch.base));
  if (base) thumb.drawImage(base, 0, 0, preview.width, preview.height);
  async function finish(blob: Blob, lines?: Uint8Array) {
    const inked = await inkedPng(blob, input, signal, lines);
    if (!base) return inked;
    const update = await createImageBitmap(inked);
    try {
      context.drawImage(base, 0, 0);
      context.clearRect(x, top, w, h);
      context.drawImage(update, x, top, w, h, x, top, w, h);
    } finally {
      update.close();
    }
    signal.throwIfAborted();
    return new Promise<Blob>((resolve, reject) =>
      canvas.toBlob((b) => (b ? resolve(b) : reject(Error("PNG")))),
    );
  }
  try {
    let done = 0;
    function paint(start: number, rows: number, rgba: Uint8Array<ArrayBuffer>) {
      start += top;
      context.putImageData(
        new ImageData(new Uint8ClampedArray(rgba.buffer, rgba.byteOffset, rgba.byteLength), w, rows),
        x,
        start,
      );
      const y = Math.round((start * preview.height) / height);
      const end = Math.round(((start + rows) * preview.height) / height);
      thumb.drawImage(
        canvas,
        x,
        start,
        w,
        rows,
        (x * preview.width) / width,
        y,
        (w * preview.width) / width,
        Math.max(1, end - y),
      );
      done += rows;
      progress(Math.floor((100 * done) / h));
    }
    const session = options.session ?? new NativeTrace();
    try {
      const lines = await session.run(frame, options, signal, paint);
      if (lines) {
        const blob = await new Promise<Blob>((resolve, reject) =>
          canvas.toBlob((b) => (b ? resolve(b) : reject(Error("PNG")))),
        );
        return await finish(blob, lines);
      }
    } finally {
      if (!options.session) await session.close();
    }
    done = 0;
    const workers = cache?.workers ?? [];
    const detail = cache?.prior || (!cache && input.params[28]) ? undefined : await detailLayers(input.tiles);
    signal.throwIfAborted();
    // Every worker has its own WASM memory and BVH. Large models share a single worker.
    const cores =
      typeof navigator !== "undefined" && Number.isFinite(navigator.hardwareConcurrency) && navigator.hardwareConcurrency > 0
        ? navigator.hardwareConcurrency
        : 2;
    const count =
      input.vertices.byteLength > 16 * 1024 * 1024
        ? 1
        : Math.min(4, Math.max(1, cores - 1));
    let onAbort: (() => void) | undefined;
    try {
      const blob = await new Promise<Blob>((resolve, reject) => {
        if (signal.aborted) {
          reject(signal.reason);
          return;
        }
        onAbort = () => reject(signal.reason);
        signal.addEventListener("abort", onAbort, { once: true });
        let next = 0;
        function dispatch(worker: Worker, init = false, reuse = false) {
          if (next >= h) return;
          const denom = Math.max(1, width * Math.max(1, spp));
          const rows = Math.min(
            Math.max(8, Math.min(32, Math.ceil(h / count), Math.floor(2097152 / denom))),
            h - next,
          );
          worker.postMessage({
            frame: reuse
              ? {
                  params: frame.params,
                  fixtures: input.fixtures,
                  grading: input.grading,
                  shadowsEnabled:input.shadowsEnabled,
                  sky: cache?.skyByWorker.get(worker) === input.sky ? new Uint8Array() : input.sky,
                  stride: input.stride,
                }
              : undefined,
            input: init ? { ...frame, edges: undefined } : undefined,
            detail: init ? detail : undefined,
            start: next,
            rows,
            spp,
            denoise,
            transparent: options.transparent,
          });
          if (init || reuse) cache?.skyByWorker.set(worker, input.sky);
          next += rows;
        }
        for (let i = 0; i < count && next < h; i++) {
          const reuse = !!workers[i];
          const worker =
            workers[i] ?? new Worker(new URL("./trace.worker.ts", import.meta.url), { type: "module" });
          if (!reuse) workers.push(worker);
          worker.onerror = (e) => reject(Error(e.message));
          worker.onmessage = ({ data }) => {
            if (!data || data.error) {
              reject(Error(data?.error ?? "Invalid trace worker reply"));
              return;
            }
            const { rgba, start, rows } = data;
            paint(start, rows, rgba);
            if (done === h) canvas.toBlob((blob) => (blob ? resolve(blob) : reject(Error("PNG"))));
            else dispatch(worker);
          };
          dispatch(worker, !reuse, reuse);
        }
      });
      return await finish(blob);
    } finally {
      if (onAbort) signal.removeEventListener("abort", onAbort);
      if (!cache) workers.forEach((worker) => worker.terminate());
    }
  } catch (error) {
    await cache?.close();
    cache = undefined;
    throw error;
  } finally {
    base?.close();
    if (cache && !signal.aborted) {
      cache.prior = { ...input };
      cache.release();
    }
  }
}
