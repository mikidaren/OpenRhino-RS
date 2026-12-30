import type { ScienceJob, ScienceResult } from "./science";

self.onmessage = async ({ data }: MessageEvent<ScienceJob>) => {
  try {
    const { url, vertices, labels, query } = data;
    const api = await import(/* @vite-ignore */ url);
    await api.default();
    const scene = api.Still.placed(vertices, new Uint8Array(4), 1, new Float32Array(28), data.placements ?? new Float32Array());
    try {
      if (data.mask) scene.textures(data.mask.tiles, data.mask.maps, data.mask.assetBase);
      const result: Omit<ScienceResult, "owners" | "assets"> = {};
      if (query.rays) result.hits = scene.science_rays(query.rays, 1);
      if (query.samples) result.factors = scene.view_factors(query.probes, labels, query.samples, 1);
      if (query.sun) result.beam = scene.direct_beam(query.probes, query.sun.direction, query.sun.dni, 1);
      if (query.radiation) {
        const { environment, surfaces } = query.radiation;
        result.radiation = scene.radiant_flux(query.probes, surfaces, environment, query.samples, 1);
      }
      if (query.schedule) {
        const { weather, stepsPerHour, groupHours } = query.schedule;
        result.solar = scene.solar_series(query.probes, weather, stepsPerHour, groupHours, 1);
      }
      self.postMessage(result, { transfer: Object.values(result).map(a => a.buffer) });
    } finally {
      scene.free();
    }
  } catch (error) {
    self.postMessage({ error: String(error) });
  }
};
