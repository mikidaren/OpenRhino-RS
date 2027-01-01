import type { DetailLayers } from "../materials/detailLayers";
import type { TraceInput } from "./trace";

type Still = {
  set_frame(params: Float32Array, sky: Uint8Array, stride: number): void;
  set_transparent(enabled: boolean): void;
  set_shadows_enabled?(enabled:boolean):void;
  set_fixtures(rows: Float32Array): void;
  grade(values: Float32Array): void;
  textures(tiles: Float32Array, atlas: Uint8Array, assetBase: number): void;
  emission(radiance: Float32Array): void;
  surface_detail(layers: Uint8Array, settings: Float32Array): void;
  strip(start: number, rows: number, spp: number, denoise: boolean): Uint8Array;
};
type Module = {
  default(): Promise<void>;
  Still: { placed(vertices: Float32Array, sky: Uint8Array, stride: number, params: Float32Array, placements: Float32Array): Still };
};
let renderer: Still;
self.onmessage = async ({
  data,
}: {
  data: {
    input?: TraceInput;
    frame?: Pick<TraceInput, "params"|"grading"|"fixtures"|"stride"|"sky"|"shadowsEnabled">;
    detail?: DetailLayers;
    start: number;
    rows: number;
    spp: number;
    denoise: boolean;
    transparent: boolean;
  };
}) => {
  const { input, start, rows } = data;
  try {
    if (data.frame) {
      const { params, sky, stride, grading, fixtures,shadowsEnabled } = data.frame;
      renderer.set_frame(params, sky, stride);
      if(shadowsEnabled===false&&!renderer.set_shadows_enabled)throw Error("Updated shadow-capable renderer required");
      renderer.set_shadows_enabled?.(shadowsEnabled??true);
      renderer.set_transparent(data.transparent);
      renderer.grade(grading);
      renderer.set_fixtures(fixtures);
    }
    if (input) {
      const api: Module = await import(/* @vite-ignore */ input.url);
      await api.default();
      renderer = api.Still.placed(input.vertices, input.sky, input.stride, input.params, input.placements ?? new Float32Array());
      renderer.set_transparent(data.transparent);
      if(input.shadowsEnabled===false&&!renderer.set_shadows_enabled)throw Error("Updated shadow-capable renderer required");
      renderer.set_shadows_enabled?.(input.shadowsEnabled??true);
      renderer.grade(input.grading);
      renderer.set_fixtures(input.fixtures);
      renderer.textures(input.tiles, input.atlas, input.assetBase);
      renderer.emission(input.emission);
      if (data.detail?.layers.length) renderer.surface_detail(data.detail.layers, data.detail.settings);
    }
    const rgba = renderer.strip(start, rows, data.spp, data.denoise);
    self.postMessage({ start, rows, rgba }, { transfer: [rgba.buffer] });
  } catch (e) {
    self.postMessage({ error: String(e) });
  }
};
