import type { ScienceJob, ScienceResult } from "./science";

self.onmessage = async ({ data }: MessageEvent<ScienceJob>) => {
  try {
    const { url, vertices, labels, query } = data;
    const api = await import(/* @vite-ignore */ url);
    await api.default();
    const scene = new api.Still(vertices, new Uint8Array(4), 1, new Float32Array(28));
    try {
      const result: Omit<ScienceResult, "owners"> = {};
      if (query.rays) result.hits = scene.science_rays(query.rays, 1);
      if (query.samples) result.factors = scene.view_factors(query.probes, labels, query.samples, 1);
      if (query.sun) result.beam = scene.direct_beam(query.probes, query.sun.direction, query.sun.dni, 1);
      self.postMessage(result, { transfer: Object.values(result).map(a => a.buffer) });
    } finally {
      scene.free();
    }
  } catch (error) {
    self.postMessage({ error: String(error) });
  }
};
