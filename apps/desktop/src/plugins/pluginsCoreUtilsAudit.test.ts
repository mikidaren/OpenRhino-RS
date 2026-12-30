import { expect, it } from "vitest";
import { context } from "../__tests__/pluginCommandProbe";
import { bibtex, citationDoi, type ExperimentResult } from "./contributions";
import { surfacePhysics, experimentManifest } from "./experiment";
import { researchExporters } from "./exporters";
import { readParameters } from "./parameters";
import { readScene } from "./scene";

it("citationDoi rejects non-strings, malformed and prototype-ish values", () => {
  expect(citationDoi(undefined)).toBeUndefined();
  expect(citationDoi(null as unknown as string)).toBeUndefined();
  expect(citationDoi(123 as unknown as string)).toBeUndefined();
  expect(citationDoi("  https://doi.org/10.3390/urbansci5040086  ")).toBe("10.3390/urbansci5040086");
  expect(citationDoi("__proto__")).toBeUndefined();
  expect(citationDoi("constructor")).toBeUndefined();
});

it("bibtex handles malformed manifests, citations and escaping", () => {
  expect(bibtex(null as unknown as Parameters<typeof bibtex>[0])).toBe("");
  const manifest = { id: "a-b", name: "A", version: "1", citations: [
    { label: "A & B {city}", url: "https://doi.org/10.3390/urbansci5040086" },
    null as unknown as { label: string },
    "raw citation",
  ] } as Parameters<typeof bibtex>[0];
  const text = bibtex(manifest);
  expect(text).toContain("title = {A \\& B \\{city\\}}");
  expect(text).toContain("doi = {10.3390/urbansci5040086}");
  expect(text).toContain("title = {raw citation}");
});

it("surfacePhysics rejects bad numeric fractions and null inputs", () => {
  expect(surfacePhysics(null as unknown as Parameters<typeof surfacePhysics>[0], {})).toEqual([]);
  const scene = {
    native: undefined,
    meshes: [{ id: "m" } as unknown as Parameters<typeof surfacePhysics>[0]["meshes"][number]],
    archPropsMap: Object.create(null),
  } as unknown as Parameters<typeof surfacePhysics>[0];
  expect(surfacePhysics(scene, { materials: { concrete: { source: "s", albedo: 0.5 } } })).toEqual([
    { id: "m", materialId: undefined, physics: null },
  ]);
  const calibratedScene = {
    native: undefined,
    meshes: [{ id: "roof" } as unknown as Parameters<typeof surfacePhysics>[0]["meshes"][number]],
    archPropsMap: { roof: { materialId: "concrete" } },
  } as unknown as Parameters<typeof surfacePhysics>[0];
  for (const albedo of [-0.01, 1.01, NaN, Infinity]) {
    expect(() => surfacePhysics(calibratedScene, { materials: { concrete: { source: "A", albedo } } })).toThrow(/albedo/);
  }
  expect(() => surfacePhysics(calibratedScene, { materials: { concrete: { source: " ", albedo: 0.5 } } })).toThrow(/source/);
});

it("surfacePhysics ignores inherited calibration entries", () => {
  const scene = {
    native: undefined,
    meshes: [{ id: "roof" } as unknown as Parameters<typeof surfacePhysics>[0]["meshes"][number]],
    archPropsMap: {},
  } as unknown as Parameters<typeof surfacePhysics>[0];
  const calibration = Object.create({ materials: { concrete: { source: "inherited", albedo: 0.5 } } });
  expect(surfacePhysics(scene, calibration as unknown as Parameters<typeof surfacePhysics>[1])).toEqual([
    { id: "roof", materialId: undefined, physics: null },
  ]);
});

it("experimentManifest clones and validates", () => {
  expect(() => experimentManifest({ id: "p", name: "P", version: "1" } as unknown as Parameters<typeof experimentManifest>[0], { name: "C", parameters: {}, options: {} }, null as unknown as Parameters<typeof experimentManifest>[2])).toThrow();
  const manifest = { id: "p", name: "P", version: "1" } as unknown as Parameters<typeof experimentManifest>[0];
  const scene = readScene(context());
  const m = experimentManifest(manifest, { name: "C", parameters: {}, options: {} }, { algorithmVersion: "1.0", seed: 7, scene });
  expect(m.seed).toBe(7);
  expect(m.commit).not.toBeUndefined();
});

it("csv escapes and survives malformed rows", async () => {
  const result: ExperimentResult = {
    manifest: {} as ExperimentResult["manifest"],
    rows: [{ label: '南,侧"1"', value: 0 }, null as unknown as ExperimentResult["rows"][number], { label: "a\nb", level: -1 }],
  };
  const blob = await researchExporters.csv(result as unknown as ExperimentResult);
  const text = await blob.text();
  expect(text).toContain('"南,侧""1"""');
  expect(text).toContain('"a\nb"');
});

it("csv handles non-array rows and prototype keys safely", async () => {
  const row = Object.create(null) as Record<string, unknown>;
  row["__proto__"] = "polluted";
  Object.defineProperty(row, "toString", { value: "x", enumerable: true });
  const result = { manifest: {} as ExperimentResult["manifest"], rows: [row] } as unknown as ExperimentResult;
  const blob = await researchExporters.csv(result);
  const text = await blob.text();
  expect(text).toContain("__proto__");
  expect(text).toContain("toString");
  const empty = await researchExporters.csv({ manifest: {} as ExperimentResult["manifest"], rows: null as unknown as ExperimentResult["rows"] } as unknown as ExperimentResult);
  expect(await empty.text()).toBe("");
});

it("json throws for undefined data", () => {
  const result = { manifest: {} as ExperimentResult["manifest"], rows: [] } as ExperimentResult;
  expect(() => researchExporters.json({ ...result, /* no geojson */ } as unknown as ExperimentResult)).not.toThrow();
  expect(() => researchExporters.geojson({ ...result, geojson: undefined } as unknown as ExperimentResult)).toThrow(/geo/);
});

it("readParameters validates numbers, bounds, choices and prototype keys", () => {
  const schema = Object.create(null) as Record<string, unknown>;
  schema["__proto__"] = { type: "number", min: 0, max: 10, default: 1 };
  schema.count = { type: "number", min: 0, max: 10 };
  schema.flag = { type: "boolean", default: false };
  schema.choice = { type: "string", choices: ["a", "b"] };
  const values = readParameters(schema as unknown as Parameters<typeof readParameters>[0], { Count: "5", choice: "a" });
  expect(values.count).toBe(5);
  expect(values.choice).toBe("a");
  expect(values.flag).toBe(false);
  expect(values["__proto__"]).toBe(1);
  expect(() => readParameters(schema as unknown as Parameters<typeof readParameters>[0], { count: "NaN" })).toThrow(/Invalid number/);
  expect(() => readParameters(schema as unknown as Parameters<typeof readParameters>[0], { count: "11" })).toThrow(/Invalid number/);
  expect(() => readParameters(schema as unknown as Parameters<typeof readParameters>[0], { count: "-1" })).toThrow(/Invalid number/);
  expect(() => readParameters(schema as unknown as Parameters<typeof readParameters>[0], { choice: "z" })).toThrow(/Invalid choice/);
  expect(() => readParameters({ count: { type: "number", min: NaN } } as unknown as Parameters<typeof readParameters>[0], { count: "5" })).toThrow(/Invalid number/);
});

it("readParameters handles null inputs gracefully", () => {
  expect(readParameters(null as unknown as Parameters<typeof readParameters>[0], null as unknown as Parameters<typeof readParameters>[1])).toEqual({});
});

it("readScene clones data and handles bad inputs", () => {
  const scene = readScene(null as unknown as Parameters<typeof readScene>[0]);
  expect(scene.meshes).toEqual([]);
  expect(scene.bounds).toBeNull();
  expect(scene.layers).toEqual([]);
  expect(scene.archPropsMap).toEqual({});
  const mesh = { id: "m0", layer: "Site", name: "M0", color: [0, 0, 0], positions: [[0, 0, 0]], normals: [], indices: [], edges: [] };
  const ctx = context([mesh as unknown as NonNullable<Parameters<typeof context>[0]>[number]]);
  const real = readScene(ctx);
  (real.meshes as unknown[]).length = 0;
  expect(ctx.allMeshesNow()).toHaveLength(1);
});

it("readScene ignores non-finite positions in bounds", () => {
  const mesh = { id: "m", layer: "Site", name: "M", color: [0, 0, 0], positions: [[NaN, 0, 0], [2, 3, 4]], normals: [], indices: [], edges: [] };
  const ctx = context([mesh as unknown as NonNullable<Parameters<typeof context>[0]>[number]]);
  const scene = readScene(ctx);
  expect(scene.bounds).toEqual({ min: [2, 3, 4], max: [2, 3, 4] });
});