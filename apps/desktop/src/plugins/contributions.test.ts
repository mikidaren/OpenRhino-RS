import { expect, it, vi } from "vitest";
import { unzipSync } from "three/examples/jsm/libs/fflate.module.js";
import { bibtex, PluginRegistry, type ExperimentResult } from "./sdk";
import { researchExporters } from "./exporters";
import { experimentManifest } from "./experiment";
import { context } from "../__tests__/pluginCommandProbe";
import { readScene } from "./scene";

const manifest = { id: "field-lab", name: "Field lab", version: "2" };

it("discovers lazy panels and exporters only while their provider is active", async () => {
  const registry = new PluginRegistry(null);
  const load = vi.fn(async () => ({ default: () => null }));
  registry.register({ manifest, panels: { field: { title: "Field", load } }, exporters: researchExporters });
  expect(load).not.toHaveBeenCalled();
  await registry.panels(manifest.id).field.load();
  expect(load).toHaveBeenCalledOnce();
  expect(registry.exporter(manifest.id, "csv")).toBe(researchExporters.csv);
  registry.disable(manifest.id);
  expect(registry.panels(manifest.id)).toEqual({});
  expect(registry.exporter(manifest.id, "csv")).toBeUndefined();
  registry.enable(manifest.id);
  expect(registry.panels(manifest.id).field.title).toBe("Field");
  registry.unregister(manifest.id);
  expect(registry.exporter(manifest.id, "zip")).toBeUndefined();
});

it("preserves DOI metadata without activating JSON contributions and escapes BibTeX", () => {
  const registry = new PluginRegistry(null);
  const plugin = registry.importManifest({
    ...manifest, panels: { bad: "code" }, exporters: { zip: "script" },
    citations: [{ label: "A & B {city}", url: "https://doi.org/10.3390/urbansci5040086" }],
  });
  expect(registry.panels(manifest.id)).toEqual({});
  expect(registry.exporter(manifest.id, "zip")).toBeUndefined();
  expect(plugin.manifest.citations?.[0].doi).toBe("10.3390/urbansci5040086");
  const text = bibtex(plugin.manifest);
  expect(text).toContain("title = {A \\& B \\{city\\}}");
  expect(text).toContain("doi = {10.3390/urbansci5040086}");
});

it("reads back an experiment ZIP with aligned CSV, JSON, georeferenced features and JSON-LD", async () => {
  const result: ExperimentResult = {
    manifest: experimentManifest(manifest, { name: "Read", options: {}, parameters: {} },
      { algorithmVersion: "2.0", seed: 41, scene: readScene(context()) }),
    rows: [{ label: '南,侧"1"', value: 0 }, { label: "a\nb", level: -1 }],
    geojson: { type: "FeatureCollection", features: [{
      type: "Feature", geometry: { type: "Point", coordinates: [116.4, 39.9] }, properties: { value: 0 },
    }] },
    jsonld: { "@context": { label: "https://schema.org/name" }, "@graph": [{ label: "南" }] },
  };
  const archive = await researchExporters.zip(result);
  const files = unzipSync(new Uint8Array(await archive.arrayBuffer()));
  const read = (name: string) => new TextDecoder().decode(files[name]);
  expect(read("results.csv")).toBe('label,value,level\r\n"南,侧""1""",0,\r\n"a\nb",,-1\r\n');
  expect(JSON.parse(read("ExperimentManifest.json"))).toEqual(result.manifest);
  expect(JSON.parse(read("results.json")).rows).toEqual(result.rows);
  expect(JSON.parse(read("results.geojson"))).toEqual(result.geojson);
  expect(JSON.parse(read("results.jsonld"))).toEqual(result.jsonld);
  expect(() => researchExporters.geojson({ ...result, geojson: undefined })).toThrow(/geo/);
});
