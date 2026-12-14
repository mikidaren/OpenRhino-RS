import { it, expect } from "vitest";
import { Object3D } from "three";
import { meshPickTargets, curvePickTargets } from "./objectPickTargets";

it("keeps exact target identities and hit tie order for every ordinary/SubD/curve mask", () => {
  const records = ["a","subd-1","b","locked","hidden","subd-2","a"].map(id => {
    const object = new Object3D();
    object.visible = id !== "hidden";
    object.userData.curveId = id;
    return {id, object};
  });
  const curves = records.map(r => r.object);
  const locked = new Set(["locked"]);
  for (let mask = 0; mask < 8; mask++) {
    const ordinary = !!(mask & 1), subd = !!(mask & 2), curve = !!(mask & 4);
    const passes = (id: string) => id.includes("subd") ? subd : ordinary;
    const expected = records.filter(r => r.object.visible && !locked.has(r.id) && passes(r.id)).map(r => r.object);
    const expectedCurves = curves.filter(o => o.visible && !locked.has(o.userData.curveId) && curve);
    expect(meshPickTargets(records, locked, ordinary, subd, passes)).toEqual(expected);
    expect(curvePickTargets(curves, locked, curve)).toEqual(expectedCurves);
  }
});

it("annotation-only picking avoids visiting dense mesh and CAD layers", () => {
  const object = new Object3D();
  object.userData.curveId = "line";
  let reads = 0;
  Object.defineProperty(object, "visible", {get() { reads++; return true; }});
  const records = Array(20000).fill({object, id: "panel"});
  const curves = Array(20000).fill(object);
  const locked = new Set<string>();
  const passes = () => false;
  const before = records.filter(r => r.object.visible && !locked.has(r.id) && passes()).map(r => r.object);
  const beforeCurves = curves.filter(o => o.visible && !locked.has(o.userData.curveId) && passes());
  expect(reads).toBe(40000);
  reads = 0;
  expect(meshPickTargets(records, locked, false, false, passes)).toEqual(before);
  expect(curvePickTargets(curves, locked, false)).toEqual(beforeCurves);
  expect(reads).toBe(0);
});
