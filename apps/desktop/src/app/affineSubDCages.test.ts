import { expect, it } from "vitest";
import { createSubDBoxCage, subdCageToMesh } from "../core/geometry/subd";
import { transformMeshLocal, type TransformMeshLocalOptions } from "../core/geometry/localOps";
import { stageAffineSubDCages } from "./affineSubDCages";

const options: TransformMeshLocalOptions[] = [
  { translate: [20, -8, 1] },
  { pivot: [3, 5, 7], rotateDeg: [0, 0, 60], scaleMatrix: [2,1,0,1,2,0,0,0,1] },
];
it.each(options)("keeps control and smooth views aligned after %o without changing Undo state", opts => {
  const cage = createSubDBoxCage();
  const before = structuredClone(cage);
  const state = new Map([["a", cage]]);
  const next = new Map(stageAffineSubDCages(state, [{id:"a"}], ["a"], opts)).get("a")!;
  for (const smooth of [false, true]) {
    const expected = transformMeshLocal(subdCageToMesh({...before, smooth}, "a"), opts);
    const actual = subdCageToMesh({...next, smooth}, "a");
    expect(actual.positions.length).toBeGreaterThan(0);
    expect(actual.positions.length).toBe(expected.positions.length);
    const errors = actual.positions.flatMap((p,i) => p.map((x,j) => Math.abs(x - expected.positions[i][j])));
    expect(Math.max(...errors)).toBeLessThan(1e-9);
  }
  expect(state.get("a")).toEqual(before);
});

it("aligns mixed output IDs and isolates copied topology and creases", () => {
  const cage = createSubDBoxCage();
  cage.creases = [[0,1]];
  const state = new Map([["a", cage]]);
  const next = new Map(stageAffineSubDCages(state, [{id:"mesh"}, {id:"a"}], ["m2","b"], options[0]));
  expect([...next.keys()]).toEqual(["a","b"]);
  const copy = next.get("b")!;
  expect(copy.name).toBe(cage.name + "_Copy");
  expect(copy.vertices[0][0]).toBe(cage.vertices[0][0] + 20);
  expect(copy.faces[0]).not.toBe(cage.faces[0]);
  expect(copy.creases![0]).not.toBe(cage.creases[0]);
  expect(state.has("b")).toBe(false);
  expect(stageAffineSubDCages(state, [{id:"mesh"}], ["m2"], options[0])).toBeUndefined();
});
