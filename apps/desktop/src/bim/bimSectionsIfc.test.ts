import { expect, it } from "vitest";
import { Vector2, Group, ShapeUtils } from "three";
import { loops, triangulate, panels, caps, mountCaps } from "./sectionCap";
import { clipBody } from "./sections";
import { drawing } from "./sectionExport";
import { aggregate } from "./exactSchedule";
import { readLabels } from "./ifc";
import type { Item } from "./index";

const square = (s: number) =>
  [
    [-s, -s],
    [s, -s],
    [s, s],
    [-s, s],
  ].map(([x, y]) => new Vector2(x, y));

it("loops and triangulate handle empty and degenerate input", () => {
  expect(loops([])).toEqual([]);
  expect(triangulate([])).toEqual([]);
  const collinear = [
    [new Vector2(0, 0), new Vector2(1, 0), new Vector2(2, 0)],
  ] as Vector2[][];
  expect(() => triangulate(collinear)).not.toThrow();
  expect(triangulate(collinear)).toEqual([]);
});

it("panels rejects degenerate planes", () => {
  const cache = {
    placement: {
      origin: { x: 0, y: 0, z: 0 },
      x_axis: { x: 1, y: 0, z: 0 },
      y_axis: { x: 0, y: 1, z: 0 },
      normal: { x: 0, y: 0, z: 1 },
    },
    positions: [
      [0, 0, 0],
      [1, 0, 0],
      [0, 1, 0],
    ],
    normals: [],
    triangleFaceIds: [],
    indices: [0, 1, 2],
    edges: [],
  } as unknown as Item["cache"];
  const item = { cache, category: "Wall", objectId: "id" } as unknown as Item;
  expect(
    panels([item], { axis: "z", position: NaN, enabled: true, flip: false } as any, new Set()),
  ).toEqual([]);
  expect(
    panels([item], { axis: "q", position: 0, enabled: true, flip: false } as any, new Set()),
  ).toEqual([]);
});

it("caps omits empty meshes and mountCaps disposes", () => {
  expect(caps([], { axis: "z", position: 0, enabled: true, flip: false } as any, false)).toEqual(
    [],
  );
  const rings = loops(square(1).map((v, i, a) => [v, a[(i + 1) % 4]]));
  const faces = triangulate(rings);
  const data = caps([{ rings, faces } as any], { axis: "x", position: 3, enabled: true, flip: true } as any, false);
  const group = new Group();
  const stop = mountCaps(group, data);
  expect(group.children.length).toBeGreaterThan(0);
  stop();
  expect(group.children.length).toBe(0);
});

it("clipBody does not emit NaN for degenerate edges", () => {
  const cache = {
    placement: {
      origin: { x: 0, y: 0, z: 0 },
      x_axis: { x: 1, y: 0, z: 0 },
      y_axis: { x: 0, y: 1, z: 0 },
      normal: { x: 0, y: 0, z: 1 },
    },
    positions: [
      [0, 0, 0],
      [2, 0, 0],
      [0, 2, 0],
    ],
    normals: [
      [0, 0, 1],
      [0, 0, 1],
      [0, 0, 1],
    ],
    triangleFaceIds: ["F"],
    indices: [0, 1, 2],
    edges: [
      [0, 0, 0],
      [2, 0, 0],
    ],
    edgeSegmentIds: ["E"],
    planarSheet: true,
  } as any;
  const clipped = clipBody(cache, 0) as any;
  expect(clipped).toBeTruthy();
  expect(clipped.edges.flat().every((n: number) => Number.isFinite(n))).toBe(true);
  expect(clipped.positions.flat().every((n: number) => Number.isFinite(n))).toBe(true);
});

it("drawing escapes markup and returns empty without finite bounds", () => {
  const sq = square(1);
  const rings = loops(sq.map((v, i, a) => [v, a[(i + 1) % 4]]));
  const faces = triangulate(rings);
  const parts = [{ rings, faces, category: "Wall", edges: [], triangles: [] } as any];
  const svg = drawing(parts, 'A<B>&"C"', "svg", false);
  expect(svg).toContain("A&lt;B&gt;&amp;&quot;C&quot;");
  expect(svg).toMatch(/viewBox="[^"]+"/);
  const bad = [{ rings: [[new Vector2(NaN, 0), new Vector2(1, 0), new Vector2(1, 1)]], faces: [], category: "Wall", edges: [], triangles: [] } as any];
  expect(drawing(bad, "T", "svg", false)).toBe("");
});

it("aggregate guards malformed and missing quantities", () => {
  const row = (metrics: any, id = "e") =>
    ({ kind: "body", entityId: id, instancePath: [], metrics }) as any;
  expect(() =>
    aggregate([null, { kind: "body" }, { kind: "body", instancePath: "x", metrics: null }] as any),
  ).not.toThrow();
  const map = aggregate([
    row({ areaM2: { method: "analytic_numeric", value: NaN }, volumeM3: { method: "analytic_numeric", value: 2 } }),
    row({ areaM2: { method: "analytic_numeric", value: 3 }, volumeM3: undefined }),
  ] as any);
  expect(map.get("e")?.area).toBeUndefined();
  expect(map.get("e")?.volume).toBeUndefined();
});

it("readLabels tolerates malformed lines and quoted commas", () => {
  const guid = "0".repeat(22);
  const src =
    `#1=IFCSLAB('${guid}',$,'A;B,C''D',$,$,#10,#11,'T',.NOTDEFINED.);` +
    `\n#2=IFCBUILDINGSTOREY('g',$,'L',$,$,#99,$,$,.ELEMENT.,$);`;
  expect(() => readLabels(src)).not.toThrow();
  const labels = readLabels(src);
  expect(labels.get(guid)?.tag).toBe("T");
  expect(labels.size).toBe(1);
});

it("readLabels skips entities missing terminators", () => {
  const guid = "1".repeat(22);
  const src = `#1=IFCSLAB('${guid}',$,'T',$,$,#2,#3,'T',.NOTDEFINED.)`;
  expect(() => readLabels(src)).not.toThrow();
  expect(readLabels(src).size).toBe(0);
});