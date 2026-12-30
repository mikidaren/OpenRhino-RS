import { expect, it } from "vitest";
import { makeBox } from "./geometry/meshBuilders";
import { parseModelLength } from "./measurement";
import { hasClosedTriangleShell, canMeasureVolume } from "./meshVolumeGate";
import { restoreProjectColors } from "./projectColors";
import { isTomo3DProjectFileName, probesProjectFile } from "./projectFileNames";
import { projectHistoryLinks } from "./projectHistory";
import type { TriMeshData } from "../types/blueprint";

it("measurement: signed negative lengths and unit suffixes", () => {
  expect(parseModelLength("-500mm")).toBeCloseTo(-0.5);
  expect(parseModelLength("+2m")).toBe(2);
  expect(parseModelLength("3ft")).toBeCloseTo(0.9144);
  expect(parseModelLength("1in")).toBeCloseTo(0.0254);
  expect(parseModelLength("2cm")).toBeCloseTo(0.02);
  expect(parseModelLength("5mm", "m")).toBeCloseTo(0.005);
});

it("measurement: malformed and non-finite strings return null", () => {
  expect(parseModelLength("")).toBeNull();
  expect(parseModelLength("   ")).toBeNull();
  expect(parseModelLength("abc")).toBeNull();
  expect(parseModelLength("NaN")).toBeNull();
  expect(parseModelLength("Infinity")).toBeNull();
  expect(parseModelLength("1e999")).toBeNull();
  expect(parseModelLength(null as unknown)).toBeNull();
  expect(parseModelLength(123 as unknown)).toBeNull();
});

it("meshVolumeGate: rejects empty, non-finite, out-of-bounds and degenerate shells", () => {
  const box = { ...makeBox(2, 3, 4, { x: 0, y: 0, z: 0 }), id: "box" } as TriMeshData;
  expect(hasClosedTriangleShell({ positions: [], indices: [] } as unknown as TriMeshData)).toBe(false);
  const nanMesh = { ...box, positions: box.positions.map((p, i) => (i === 0 ? [NaN, p[1], p[2]] : p)) } as TriMeshData;
  expect(hasClosedTriangleShell(nanMesh)).toBe(false);
  const oob = { ...box, indices: [...box.indices.slice(0, 3), 999, ...box.indices.slice(4)] } as TriMeshData;
  expect(hasClosedTriangleShell(oob)).toBe(false);
  expect(canMeasureVolume(box, 0)).toBe(false);
  expect(canMeasureVolume(box, NaN)).toBe(false);
  expect(canMeasureVolume(null, 5)).toBe(false);
});

it("meshVolumeGate: accepts closed solid", () => {
  const box = { ...makeBox(2, 3, 4, { x: 0, y: 0, z: 0 }), id: "box" } as TriMeshData;
  expect(hasClosedTriangleShell(box)).toBe(true);
  expect(canMeasureVolume(box, 24)).toBe(true);
});

it("projectColors: rejects malformed rows, out-of-range channels, prototype pollution", () => {
  const mesh = { ...makeBox(1, 1, 1, { x: 0, y: 0, z: 0 }), id: "m", positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]] } as TriMeshData;
  const colors = mesh.positions.map(() => [0, 128, 255] as [number, number, number]);
  const protoSource = Object.create({ vertexColors: colors });
  expect(() => restoreProjectColors(mesh, protoSource, true)).not.toThrow();
  expect(mesh.vertexColors).toBeUndefined();
  expect(() => restoreProjectColors(mesh, { vertexColors: colors.slice(1) } as never, true)).toThrow(/vertexColors/);
  expect(() => restoreProjectColors(mesh, { vertexColors: colors.map(() => [0, NaN, 0]) } as never, true)).toThrow(/vertexColors/);
  expect(() => restoreProjectColors(mesh, { vertexColors: colors.map(() => [0, -1, 256]) } as never, true)).toThrow(/vertexColors/);
});

it("projectColors: heatmap meta validates fields", () => {
  const mesh = { ...makeBox(1, 1, 1, { x: 0, y: 0, z: 0 }), id: "m2", positions: [[0, 0, 0]] } as TriMeshData;
  const legend = { title: "T", unit: "u", minValue: 0, maxValue: 1, palette: "viridis" };
  restoreProjectColors(mesh, { heatmapMeta: legend }, true);
  expect(mesh.heatmapMeta).toEqual(legend);
  expect(() => restoreProjectColors(mesh, { heatmapMeta: { ...legend, minValue: Infinity } } as never, true)).toThrow(/heatmapMeta/);
});

it("projectFileNames: validates extensions and rejects invalid names", () => {
  expect(isTomo3DProjectFileName("x.tomo3d.json")).toBe(true);
  expect(isTomo3DProjectFileName("x.blueprint.json")).toBe(true);
  expect(isTomo3DProjectFileName("X.TOMO3D.JSON")).toBe(true);
  expect(isTomo3DProjectFileName("model.obj")).toBe(false);
  expect(isTomo3DProjectFileName("scene.json")).toBe(false);
  expect(isTomo3DProjectFileName("")).toBe(false);
  expect(isTomo3DProjectFileName("   ")).toBe(false);
  expect(isTomo3DProjectFileName("a<b.tomo3d.json")).toBe(false);
  expect(isTomo3DProjectFileName("CON.tomo3d.json")).toBe(false);
  expect(isTomo3DProjectFileName("foo.tomo3d.json ")).toBe(false);
  expect(isTomo3DProjectFileName("foo.tomo3d.json.")).toBe(false);
  expect(probesProjectFile("Pearl.ORBP")).toBe(true);
  expect(probesProjectFile("")).toBe(false);
});

it("projectHistory: validates links and prevents mutation/cycles", () => {
  const meshes = ["a", "b"].map((id) => ({ id }));
  const raw = [["b", "a"]] as [string, string][];
  const rawCopy = JSON.parse(JSON.stringify(raw));
  const out = projectHistoryLinks(raw, meshes, [], "open");
  expect(out).toEqual([["b", "a"]]);
  expect(raw).toEqual(rawCopy);
  expect(() => projectHistoryLinks([["a", "a"]] as never, meshes, [], "open")).toThrow(/Ambiguous|Cyclic/);
  expect(() => projectHistoryLinks([["b", "x"]] as never, meshes, [], "open")).toThrow(/Missing/);
  expect(projectHistoryLinks(undefined, meshes, [], "open")).toEqual([]);
});