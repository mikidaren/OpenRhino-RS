import type { PluginCommand, PluginCommandHandler, PluginHostApi, ParameterValues } from "./sdk";
import type { ParameterSchema } from "./parameters";

export const factorFields: ParameterSchema = {
  Width: { type: "number", default: 100, min: 0.001 },
  Depth: { type: "number", default: 80, min: 0.001 },
  OriginX: { type: "number", default: 0 },
  OriginY: { type: "number", default: 0 },
  Height: { type: "number", default: 1.5 },
  Cols: { type: "number", default: 20, min: 1, max: 512 },
  Rows: { type: "number", default: 16, min: 1, max: 512 },
  Samples: { type: "number", default: 1024, min: 1, max: 65536 },
  VegetationLayer: { type: "string", default: "Vegetation" },
  GroundLayer: { type: "string", default: "Ground" },
  Metric: { type: "string", choices: ["SVF", "GVI"], default: "SVF" },
};

export async function solveGrid(host: PluginHostApi, p: ParameterValues, query: Pick<import("./science").ScienceQuery, "schedule" | "radiation"> = {}, scene = host.readScene()) {
  const width = Number(p.Width), depth = Number(p.Depth), z = Number(p.Height);
  const x = Number(p.OriginX), y = Number(p.OriginY);
  const cols = Number(p.Cols), rows = Number(p.Rows), samples = Number(p.Samples);
  if (![cols, rows, samples].every(n => Number.isInteger(n) && n >= 1)) throw new Error("Cols, Rows, Samples 必须是正整数");
  if (![x, y, z, width, depth].every(Number.isFinite) || width <= 0 || depth <= 0) throw new Error("Invalid grid bounds");
  if (p.VegetationLayer === p.GroundLayer) throw new Error("植被、地面图层必须不同");
  const meshes = scene.meshes.filter(m => !m.heatmapMeta);
  const probes = new Float32Array(rows * cols * 6);
  for (let i = 0; i < rows * cols; i++) {
    probes.set([x + (i % cols + 0.5) * width / cols, y + (Math.floor(i / cols) + 0.5) * depth / rows, z, 0, 0, 1], i * 6);
  }
  const { factors, assets, solar, radiation } = await host.solveScene(meshes, {
    assetLayers: { vegetation: String(p.VegetationLayer), ground: String(p.GroundLayer) },
    ...query, probes, samples, classes: meshes.map(m => m.layer === p.VegetationLayer ? "vegetation"
      : m.layer === p.GroundLayer ? "ground" : "building"),
  });
  if (factors?.length !== rows * cols * 8) throw new Error("Incomplete view factors");
  return { factors, assets, solar, radiation, probes, width, depth, x, y, z, cols, rows, samples, meshCount: meshes.length };
}

type Grid = Awaited<ReturnType<typeof solveGrid>>;

export async function publishGrid(host: PluginHostApi, grid: Grid, metric: string, unit: string, values: (number | null)[]) {
  const { width, depth, cols, rows, x, y, z } = grid;
  const layer = "Microclimate::" + metric;
  const { buildGridHeatmap } = await import("./urbanMicroclimatePlugin");
  const mesh = buildGridHeatmap({ name: metric, layer, title: metric, unit, width, depth, cols, rows,
    values, turbo: false });
  for (const point of mesh.positions) {
    point[0] += x;
    point[1] += y;
    point[2] = z;
  }
  if (!host.publish([mesh], [], metric, layer)) throw new Error("Result geometry could not be committed");
}

const run: PluginCommandHandler = async ({ host, parameters: p, report }) => {
  const grid = await solveGrid(host, p);
  const { factors, assets, probes, cols, rows, samples, meshCount } = grid;
  const data = Array.from({ length: rows * cols }, (_, i) => ({
    ...(assets && { assetInstances: assets.instances, assetSourceFaces: assets.sourceFaces,
      assetPlacedFaces: assets.placedFaces, assetCutouts: assets.masked }),
    x: probes[6*i], y: probes[6*i+1], z: probes[6*i+2],
    SVF: factors[8*i], vegetation: factors[8*i+1], building: factors[8*i+2], ground: factors[8*i+3],
    skySphere: factors[8*i+4], GVI: factors[8*i+5], buildingSphere: factors[8*i+6], groundSphere: factors[8*i+7],
  }));
  const metric = p.Metric === "GVI" ? "GVI" : "SVF";
  await publishGrid(host, grid, metric, "1", data.map(row => row[metric]));
  report?.({ rows: data });
  host.log("result", `ViewFactors: ${metric}, ${cols} × ${rows}, ${samples * 2} rays/probe, ${meshCount} meshes`);
  return true;
};

export const viewFactors: PluginCommand = {
  fields: factorFields, schema: factorFields,
  async handler(input) {
    try { return await run(input); }
    catch (error) { input.host.log("error", String(error)); return true; }
  },
};
