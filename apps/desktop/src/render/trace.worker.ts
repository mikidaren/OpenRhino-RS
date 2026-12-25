import type { TraceInput } from "./trace";

type Still = { strip(start: number, rows: number, spp: number): Uint8Array };
type Module = {
  default(): Promise<void>;
  Still: new (vertices: Float32Array, sky: Uint8Array, stride: number, params: Float32Array) => Still;
};
let renderer: Still;
self.onmessage = async ({ data }: { data: { input?: TraceInput; start: number; rows: number } }) => {
  const { input, start, rows } = data;
  try {
    if (input) {
      const api: Module = await import(/* @vite-ignore */ input.url);
      await api.default();
      renderer = new api.Still(input.vertices, input.sky, input.stride, input.params);
    }
    const rgba = renderer.strip(start, rows, 24);
    self.postMessage({ start, rows, rgba }, { transfer: [rgba.buffer] });
  } catch (e) {
    self.postMessage({ error: String(e) });
  }
};
