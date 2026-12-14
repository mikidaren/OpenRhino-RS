import { expect, it } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import { computeMeshStats } from "../../core/geometry/localOps";
import { extractCoplanarFaceRegion } from "../../rhino/arch";
import { beginPushPull, captureFacePick, editableFaceSource } from "./pushPullEdit";

const source = {...makeBox(6,4,3,{x:0,y:0,z:1.5}), id:"box", layer:"L1"};
const face = Array.from({length:12}, (_,i) => extractCoplanarFaceRegion(source,i)!).find(f => f.normal[2]===1)!;
const edit = () => beginPushPull(source,face,true);

it.each([-0.0005,0.000005])("commits the exact preview once for %s metres", d => {
  const before = structuredClone(source);
  const tx = edit();
  const result = tx.preview(d);
  if (result.kind !== "shell") throw new Error("Expected a proven box");
  expect(computeMeshStats(result.mesh).volume).toBeCloseTo(72+24*d,10);
  expect(tx.confirm(d,source,face,true)).toBe(result.mesh);
  expect(() => tx.confirm(d,source,face,true)).toThrow();
  expect(source).toEqual(before);
});

it("rejects stale edits including an equal-ID replacement and a different face", () => {
  for (const args of [
    [1,structuredClone(source),face,true], [1,source,extractCoplanarFaceRegion(source,4),true],
    [1,source,null,true], [1,source,face,false], [1.000001,source,face,true],
    [1,undefined,face,true],
  ] as Parameters<ReturnType<typeof edit>["confirm"]>[]) {
    const tx = edit();
    tx.preview(1);
    expect(() => tx.confirm(...args)).toThrow();
  }
  const tx = edit();
  tx.preview(1);
  tx.cancel();
  expect(() => tx.confirm(1,source,face,true)).toThrow();
});

it("never recycles a prior valid shell after a collapse or invalid distance", () => {
  for (const distance of [0, NaN, Infinity, -3, -4]) {
    const tx = edit();
    expect(tx.preview(1).kind).toBe("shell");
    expect(tx.preview(distance).kind).toBe("invalid");
    expect(() => tx.confirm(distance,source,face,true)).toThrow();
  }
});

it("checks object, layer and ownership masks even on a previously picked face", () => {
  const scene = { meshes:[source], layers:[], locked:[], hidden:[], deleted:[], linked:false };
  const mask = {meshIds:[],curveIds:[]};
  expect(editableFaceSource(source.id,scene)).toBe(source);
  for (const patch of [
    {locked:["box"]}, {hidden:["box"]}, {deleted:["box"]}, {linked:true},
    {meshes:[]}, {meshes:[source,source]}, {layers:[{name:"L1",color:source.color,layerLocked:mask}]},
    {layers:[{name:"L1",color:source.color,layerHidden:mask}]},
  ]) expect(editableFaceSource(source.id,{...scene,...patch})).toBeUndefined();
});

it("does not invent a shell preview for a general mesh", () => {
  const oblique = structuredClone(source);
  for (const p of oblique.positions) p[0] += p[1] * 0.1;
  const tx = beginPushPull(oblique,face,true);
  expect(tx.preview(-1).kind).toBe("unverified");
  expect(() => tx.confirm(-1,oblique,face,true)).toThrow(/Cannot safely push inward/);
});

it("expires both typed and cached previews on owner, document or selection change", () => {
  const start = {face,session:{},revision:1,meshes:[source],selectedMeshIds:[] as string[],selectedCurveIds:[] as string[],
    locked:[],hidden:[],deleted:[],linked:false,layers:[]};
  for (const change of [{session:{}},{revision:2},{selectedMeshIds:["B"]},{selectedCurveIds:["C"]},
    {face:null},{meshes:[structuredClone(source)]},{linked:true},{locked:["box"]},{face:{...face}}]) {
    let live:ReturnType<Parameters<typeof captureFacePick>[1]> = start;
    const begin = captureFacePick(face, () => live)!;
    live = {...start,selectedMeshIds:[],selectedCurveIds:[]};
    const tx = begin(face,true,source)!;
    const direct = begin(face,true)!;
    expect(tx.preview(1).kind).toBe("shell");
    live={...start,...change};
    expect(begin(face,true)).toBeUndefined();
    expect(tx.isCurrent()).toBe(false);
    expect(tx.preview(1).kind).toBe("invalid");
    expect(()=>direct.confirm(1,source,face,true)).toThrow();
    expect(()=>tx.confirm(1,source,face,true)).toThrow();
  }
});
