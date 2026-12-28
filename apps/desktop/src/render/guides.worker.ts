import { zipSync } from "three/examples/jsm/libs/fflate.module.js";
import { lineworkPng } from "./linework";
import { guidePng } from "./guidePng";
type Input = {
  mask?: { tiles: Float32Array; maps: Uint8Array };
  segments: Float32Array;
  url: string;
  params: Float32Array;
  vertices: Float32Array;
  labels: Uint32Array;
  far: number;
  width: number;
  height: number;
};
self.onmessage = async ({ data }: MessageEvent<Input>) => {
  try {
    const { url, params, vertices, labels, far, width, height } = data;
    const api = await import(/* @vite-ignore */ url);
    await api.default();
    const still = new api.Still(vertices, new Uint8Array(4), 1, params);
    if (data.mask) still.textures(data.mask.tiles, data.mask.maps, 0);
    // Each scanline starts with PNG filter type 0.
    const rgb = new Uint8Array(height * (width * 3 + 1));
    const world = new Uint8Array(rgb.length);
    const view = new Uint8Array(rgb.length);
    const depth = new Uint8Array(height * (width * 2 + 1));
    const ao = new Uint8Array(height * (width + 1));
    for (let first = 0; first < height; first += 64) {
      const rows = Math.min(64, height - first);
      const block: Uint8Array = still.guides(first, rows, labels, far);
      let k = 0;
      for (let y = first; y < first + rows; y++) {
        let i = y * (width * 3 + 1) + 1,
          j = y * (width * 2 + 1) + 1,
          a = y * (width + 1) + 1;
        for (let x = 0; x < width; x++) {
          rgb[i++] = block[k++];
          rgb[i++] = block[k++];
          rgb[i++] = block[k++];
          depth[j++] = block[k++];
          depth[j++] = block[k++];
          ao[a++] = block[k++];
          for (let c = i - 3; c < i; c++) world[c] = block[k++];
          for (let c = i - 3; c < i; c++) view[c] = block[k++];
        }
      }
      self.postMessage({ percent: Math.floor(((first + rows) * 95) / height) });
    }
    const lines = still.linework(data.segments, 1);
    still.free();
    const zip = zipSync(
      {
        ...lineworkPng(width, height, lines),
        "Material-ID.png": guidePng(width, height, 3, rgb),
        "Normal-World.png": guidePng(width, height, 3, world),
        "Normal-View.png": guidePng(width, height, 3, view),
        "Depth.png": guidePng(width, height, 2, depth),
        "AO.png": guidePng(width, height, 1, ao),
        "depth.json": new TextEncoder().encode(
          JSON.stringify({
            near: 0,
            far,
            background: 65535,
            maxSample: 65534,
            reference: "Axial distance from the near plane, in scene units",
          }),
        ),
      },
      { level: 0 },
    );
    self.postMessage({ zip }, { transfer: [zip.buffer] });
  } catch (e) {
    self.postMessage({ error: String(e) });
  }
};
