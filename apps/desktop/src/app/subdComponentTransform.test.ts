import { expect, it } from "vitest";
import type { SubDComponent } from "../types/blueprint";
import { resolveControlVertices, stageComponentTransform } from "./subdComponentTransform";

const pick = (controlComponent?: SubDComponent, meshId = "a") =>
  ({ meshId, controlComponent, vertexIndices: [4], triangleIndices: [0] });
const face = pick({ kind: "face", index: 0 });
const edge = pick({ kind: "edge", vertices: [1, 4] });
const vertex = pick({ kind: "vertex", index: 1 });
const cage = {
  vertices: [[0,0,0],[2,0,0],[2,2,0],[0,2,0],[4,0,0]],
  faces: [[0,1,2,3],[1,4,2]], name: "a", layer: "Default",
  smooth: true, level: 2, color: [50,70,90], creases: [[0,1]],
  softCreases: [[1,4,0.6,0.4]],
};
type Cage = import("../core/geometry/subd").SubDCage & { softCreases: [number,number,number,number][] };
const cages = new Map([["a", cage as Cage], ["b", {...cage, name: "b"} as Cage]]);
const eligible = new Set(cages.keys());

it("combines overlapping faces, reversed edges and vertices once per authored parent", () => {
  const picks = [face, edge, vertex, pick({kind:"edge",vertices:[4,1]}), pick({kind:"vertex", index:1},"b")];
  const group = resolveControlVertices(cages, picks, eligible);
  if (!group.ok) throw Error(group.message);
  expect(group.center).toEqual([2,1,0]);
  expect(group.count).toBe(6);
  const result = stageComponentTransform(cages,picks,eligible,{translate:[1,0,2]});
  if (!result.ok) throw Error(result.message);
  expect(result.changed).toBe(6);
  const a = result.nextCages.get("a")! as Cage;
  expect(a.vertices).toEqual(cage.vertices.map(([x,y])=>[x+1,y,2]));
  expect(result.nextCages.get("b")!.vertices.slice(0,3)).toEqual([[0,0,0],[3,0,2],[2,2,0]]);
  expect(a.faces).toEqual(cage.faces);
  expect(a.creases).toEqual(cage.creases);
  expect(a.softCreases).toEqual(cage.softCreases);
  a.softCreases[0][2] = 0;
  expect(cage.softCreases[0][2]).toBe(0.6);
  expect(cage.vertices[1]).toEqual([2,0,0]);
});

it("uses selected bounds by default; explicit Gumball pivot and matrix win", () => {
  const scale = stageComponentTransform(cages,[edge],eligible,{scale:[2,1,1]});
  if (!scale.ok) throw Error(scale.message);
  expect(scale.nextCages.get("a")!.vertices[1]).toEqual([1,0,0]);
  expect(scale.nextCages.get("a")!.vertices[4]).toEqual([5,0,0]);
  expect(scale.nextCages.get("b")).toBe(cages.get("b"));
  const turn = stageComponentTransform(cages,[vertex],eligible,{
    pivot:[0,0,0],scaleMatrix:[2,1,0,1,2,0,0,0,1],rotateDeg:[0,0,90],
  });
  if (!turn.ok) throw Error(turn.message);
  const v = turn.nextCages.get("a")!.vertices;
  expect(v[1][0]).toBeCloseTo(-2);
  expect(v[1][1]).toBeCloseTo(4);
  expect(v[4]).toEqual([4,0,0]);
});

it("rejects stale, render-only, diagonal, missing and locked picks atomically", () => {
  for (const invalid of [pick(), pick({kind:"edge",vertices:[0,2]}), pick({kind:"edge",vertices:[1,1]}),
    pick({kind:"face",index:2}), pick({kind:"vertex",index:1.1}), pick({kind:"vertex",index:0},"b"),
    pick({kind:"vertex",index:0},"gone")]) {
    expect(stageComponentTransform(cages,[face,invalid],new Set(["a"]),{translate:[0,0,3]}).ok).toBe(false);
  }
  expect(cage.vertices[0]).toEqual([0,0,0]);
});

it("does not stage a fake copy, invalid delta or spurious history change", () => {
  expect(stageComponentTransform(cages,[face],eligible,{copy:true}).ok).toBe(false);
  expect(stageComponentTransform(cages,[face],eligible,{scaleMatrix:[1]}).ok).toBe(false);
  expect(stageComponentTransform(cages,[face],eligible,{translate:[0,0,NaN]}).ok).toBe(false);
  const same = stageComponentTransform(cages,[vertex],eligible,{rotateDeg:[0,0,90]});
  if (!same.ok) throw Error(same.message);
  expect(same.changed).toBe(0);
  expect(same.touched.size).toBe(0);
});
