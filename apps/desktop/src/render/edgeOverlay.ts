export type Stroke = Readonly<{ width: number; opacity: number }>;
export type EdgeInput = {
  url: string;
  width: number;
  height: number;
  vertices: Float32Array;
  placements?: Float32Array;
  params: Float32Array;
  edges?: {
    segments: Float32Array;
    mask?: { tiles: Float32Array; maps: Uint8Array };
    stroke: Stroke;
  };
};

export async function edgeLayer(input: EdgeInput, signal: AbortSignal) {
  const { width, height, params, vertices, url, edges } = input;
  if (!edges?.segments?.length) return;
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) {
    throw new Error("invalid dimensions");
  }
  signal.throwIfAborted();
  let worker: Worker | undefined;
  let abort: (() => void) | undefined;
  try {
    worker = new Worker(new URL("./guides.worker.ts", import.meta.url), { type: "module" });
    const pixels = await new Promise<Uint8Array>((resolve, reject) => {
      abort = () => reject(signal.reason);
      signal.addEventListener("abort", abort, { once: true });
      worker!.onmessage = ({ data }) => data?.error ? reject(Error(data.error)) : resolve(data.lines);
      worker!.onerror = (e: ErrorEvent) => reject(Error(e.message));
      worker!.postMessage({ width, height, params, vertices, placements: input.placements, url, ...edges });
    });
    return inkCanvas(width, height, pixels, edges.stroke?.opacity);
  } finally {
    if (abort) signal.removeEventListener("abort", abort);
    worker?.terminate();
  }
}

function inkCanvas(width: number, height: number, pixels: Uint8Array, opacity: number) {
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) {
    throw new Error("invalid dimensions");
  }
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("2D context unavailable");
  const ink = context.createImageData(width, height);
  const alpha = Number.isFinite(opacity) ? opacity : 1;
  const limit = Math.min(pixels?.length ?? 0, ink.data.length / 4);
  for (let i = 0; i < limit; i++) ink.data[4 * i + 3] = (pixels[i] ?? 0) * alpha;
  context.putImageData(ink, 0, 0);
  return canvas;
}

export async function inkedPng(blob: Blob, input: EdgeInput, signal: AbortSignal, lines?: Uint8Array) {
  signal.throwIfAborted();
  const hasSegments = !!input?.edges?.segments?.length;
  const ink = lines && hasSegments
    ? inkCanvas(input.width, input.height, lines, input.edges!.stroke.opacity)
    : hasSegments || lines
      ? await edgeLayer(input, signal)
      : undefined;
  if (!ink) return blob;
  let image: ImageBitmap | undefined;
  try {
    image = await createImageBitmap(blob);
    const ctx = ink.getContext("2d");
    if (!ctx) throw new Error("2D context unavailable");
    ctx.globalCompositeOperation = "destination-over";
    ctx.drawImage(image, 0, 0);
    image.close();
    image = undefined;
    return await new Promise<Blob>((resolve, reject) =>
      ink.toBlob((b) => (b ? resolve(b) : reject(Error("PNG")))));
  } finally {
    image?.close();
  }
}