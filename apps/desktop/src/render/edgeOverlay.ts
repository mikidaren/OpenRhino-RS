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
  if (!edges?.segments.length) return;
  signal.throwIfAborted();
  const worker = new Worker(new URL("./guides.worker.ts", import.meta.url), { type: "module" });
  let abort: () => void;
  try {
    const pixels = await new Promise<Uint8Array>((resolve, reject) => {
      abort = () => reject(signal.reason);
      signal.addEventListener("abort", abort, { once: true });
      worker.onmessage = ({ data }) => data.error ? reject(Error(data.error)) : resolve(data.lines);
      worker.onerror = e => reject(Error(e.message));
      worker.postMessage({ width, height, params, vertices, placements: input.placements, url, ...edges });
    });
    return inkCanvas(width, height, pixels, edges.stroke.opacity);
  } finally {
    signal.removeEventListener("abort", abort!);
    worker.terminate();
  }
}

function inkCanvas(width: number, height: number, pixels: Uint8Array, opacity: number) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d")!;
  const ink = context.createImageData(width, height);
  for (let i = 0; i < pixels.length; i++) ink.data[4 * i + 3] = pixels[i] * opacity;
  context.putImageData(ink, 0, 0);
  return canvas;
}

export async function inkedPng(blob: Blob, input: EdgeInput, signal: AbortSignal, lines?: Uint8Array) {
  signal.throwIfAborted();
  const ink = lines && input.edges?.segments.length
    ? inkCanvas(input.width, input.height, lines, input.edges.stroke.opacity)
    : await edgeLayer(input, signal);
  if (!ink) return blob;
  const image = await createImageBitmap(blob);
  const ctx = ink.getContext("2d")!;
  ctx.globalCompositeOperation = "destination-over";
  ctx.drawImage(image, 0, 0);
  image.close();
  return new Promise<Blob>((resolve, reject) =>
    ink.toBlob(b => b ? resolve(b) : reject(Error("PNG"))));
}
