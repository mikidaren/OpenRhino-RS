import { resolveCommandInput } from "../../rhino/commands";
import { rhinoFaceEditOwner, sketchPullOwner } from "./faceEditOwner";
import { readPushPullInput, createPushPullTextIntent } from "./pushPullInput";
import { describe, expect, it } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import { computeMeshStats } from "../../core/geometry/localOps";
import { extractCoplanarFaceRegion } from "../../rhino/arch";
import { beginFaceCopy, beginPushPull, captureFacePick, captureOrdinaryFaceStamp, editableFaceSource } from "./pushPullEdit";

import { hasClosedTriangleShell } from "../../core/meshVolumeGate";
import { triangleMetrics } from "../../core/geometry/triangleMetrics";
import type { TriMeshData } from "../../types/blueprint";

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

const boxCorners=[[0,0,0],[4,0,0],[4,3,0],[0,3,0],[0,0,2],[4,0,2],[4,3,2],[0,3,2]] as TriMeshData["positions"];
const boxIndices=[0,2,1,0,3,2,4,5,6,4,6,7,0,1,5,0,5,4,1,2,6,1,6,5,2,3,7,2,7,6,3,0,4,3,4,7];
function fixture() {
  const source: TriMeshData = {
    id:"box",name:"Box",layer:"Facade",color:[1,2,3],opacity:.55,roughness:.27,metalness:.3,
    positions:boxIndices.map(i=>[...boxCorners[i]!]),indices:boxIndices.map((_,i)=>i),edges:[],
    normals:boxIndices.map((_,i)=>i>=6&&i<12?[0,0,1]:[0,0,-1]),
  };
  const face=extractCoplanarFaceRegion(source,2)!;
  const doc={
    meshes:[source],layers:[{name:"Facade",color:[1,2,3] as [number,number,number]}],
    hidden:[] as string[],locked:[] as string[],deleted:[] as string[],
    linked:false,session:{},revision:0,face,
    selectedMeshIds:[] as string[],selectedCurveIds:[] as string[],
  };
  return {source,face,doc};
}
describe("Alt+Move copies a complete planar subface, not its owning solid",()=>{
 it("keeps the closed owner, produces only the moved 12 m² open top, and captures one transaction",()=>{
   const {source,face,doc}=fixture(), original=structuredClone(source);
   expect(hasClosedTriangleShell(source)).toBe(true);
   const edit=beginFaceCopy(face,()=>doc)!;
   const copy=edit.finish([2,0,0],"new","Box Face")!;
   expect(copy.indices).toHaveLength(6);
   expect(copy.edges).toHaveLength(8);
   expect(copy.normals.every(n=>n.join()==="0,0,1")).toBe(true);
   expect(triangleMetrics(copy.positions,copy.indices).surfaceArea).toBe(12);
   expect(hasClosedTriangleShell(copy)).toBe(false);
   expect(copy.positions.map(v=>v[2])).toEqual([2,2,2,2,2,2]);
   expect(Math.min(...copy.positions.map(v=>v[0]))).toBe(2);
   expect(copy).toMatchObject({id:"new",name:"Box Face",layer:"Facade",color:[1,2,3],opacity:.55,roughness:.27,metalness:.3});
   expect(source).toEqual(original);
   expect(edit.finish([3,0,0],"other","Other")).toBeUndefined();
 });
 it("rejects an incomplete but geometrically plausible render triangle",()=>{
   const {face,doc}=fixture();
   face.triangleIndices=[2];face.area=6;
   expect(()=>beginFaceCopy(face,()=>doc)).toThrow(/complete/);
 });
 it("retains one unique destination layer and a separate cancellation lifetime",()=>{
   const {face,doc}=fixture();
   const live=()=>doc, layer=doc.layers[0];
   const copy=beginFaceCopy(face,live)!;
   const pull=captureFacePick(face,live)!;
   doc.layers=[];
   expect(copy.current()).toBe(false);
   expect(beginFaceCopy(face,live)).toBeUndefined();
   expect(pull.current()).toBe(true); // missing-layer tolerance is ordinary PushPull policy
   doc.layers=[layer,{...layer}];
   expect(copy.current()).toBe(false);
   expect(beginFaceCopy(face,live)).toBeUndefined();
   expect(pull.current()).toBe(true);
   doc.layers=[layer];
   const cancelled=beginFaceCopy(face,live)!;
   cancelled.cancel();
   expect(cancelled.finish([0,0,2],"other","Other")).toBeUndefined();
   expect(pull.current()).toBe(true);
 });
 it("refuses a disjoint region and a locked source layer",()=>{
   const {source,face,doc}=fixture();
   source.positions.push([9,9,2],[10,9,2],[9,10,2]);source.indices.push(36,37,38);
   face.triangleIndices.push(12);face.area+=.5;
   expect(()=>beginFaceCopy(face,()=>doc)).toThrow(/complete/);
   face.triangleIndices.pop();face.area-=.5;
   doc.layers=[{...doc.layers[0]!,layerLocked:true} as typeof doc.layers[number]];
   expect(beginFaceCopy(face,()=>doc)).toBeUndefined();
 });
 it("rejects duplicate faces, out-of-range indices, and zero displacement",()=>{
   const {source,face,doc}=fixture();
   const legal=[...face.triangleIndices];
   face.triangleIndices=[legal[0]!,legal[0]!];expect(()=>beginFaceCopy(face,()=>doc)).toThrow(/complete/);
   face.triangleIndices=legal;source.indices[6]=999;
   expect(()=>beginFaceCopy(face,()=>doc)).toThrow();
   source.indices[6]=6;
   expect(()=>beginFaceCopy(face,()=>doc)!.finish([0,0,0],"other","Other")).toThrow(/nonzero/);
 });
});

describe("one ordinary face stamp governs typed, cached preview, and Alt+Move freshness",()=>{
  it("pins the authored face and source and rechecks operation-only admission",()=>{
    const {source,face,doc}=fixture();
    let admit=true;
    const pick=captureOrdinaryFaceStamp(face,()=>doc,(_scene,layer)=>admit&&layer==="Facade")!;
    expect(pick.source).toBe(source);
    expect(pick.current()).toBe(true);
    admit=false;
    expect(pick.current()).toBe(false);
    expect(captureOrdinaryFaceStamp(face,()=>doc,()=>false)).toBeUndefined();
  });

  it.each([
    "session", "revision", "source", "repeatedId", "face", "clear", "meshPick", "curvePick",
    "locked", "hidden", "deleted", "linked", "layerHidden", "layerLocked",
  ] as const)("refuses both commands after a %s change",change=>{
    const {source,face,doc}=fixture();
    let live:ReturnType<Parameters<typeof captureFacePick>[1]>=doc;
    const begin=captureFacePick(face,()=>live)!;
    const copy=beginFaceCopy(face,()=>live)!;
    const typed=begin(face,true)!;
    const preview=begin(face,true,source)!;
    expect(preview.preview(1).kind).toBe("shell");
    const mask={meshIds:[],curveIds:[]};
    const patches={
      session:{session:{}},revision:{revision:doc.revision+1},
      source:{meshes:[structuredClone(source)]},repeatedId:{meshes:[source,source]},
      face:{face:{...face}},clear:{face:null},
      meshPick:{selectedMeshIds:["another"]},curvePick:{selectedCurveIds:["another"]},
      locked:{locked:[source.id]},hidden:{hidden:[source.id]},deleted:{deleted:[source.id]},linked:{linked:true},
      layerHidden:{layers:[{...doc.layers[0],layerHidden:mask}]},layerLocked:{layers:[{...doc.layers[0],layerLocked:mask}]},
    };
    live={...doc,...patches[change]};
    expect(copy.current()).toBe(false);
    expect(copy.finish([0,0,2],"new","Face")).toBeUndefined();
    expect(begin(face,true)).toBeUndefined();
    expect(preview.isCurrent()).toBe(false);
    expect(preview.preview(1).kind).toBe("invalid");
    expect(()=>typed.confirm(1,source,face,true)).toThrow();
    expect(()=>preview.confirm(1,source,face,true)).toThrow();
  });
});


describe('Ordinary signed-distance input',()=>{
  const parsed=(raw:string)=>resolveCommandInput(raw)!;
  it("distinguishes the catalog default from a supplied distance, including macro and mode-only paths",()=>{
    const bare=parsed("PushPull");
    expect(bare.options.Distance).toBe("3.0");
    for(const command of [bare,{...bare,hasExplicitArgs:true},parsed("PP Mode=Extrude")])
      expect(readPushPullInput(command,"m",true)).toEqual({kind:"prompt",extrude:true});
    expect(readPushPullInput(parsed("PushPull Mode=Extend"),"m",true)).toEqual({kind:"prompt",extrude:false});
    expect(readPushPullInput(parsed("PushPull Distance=3.0"),"m",true))
      .toEqual({kind:"ready",distance:3,extrude:true});
  });
  it("preserves the positional input, canonical and existing distance aliases and move mode",()=>{
    for(const raw of ["qq -250mm","PP Dist=-250mm","PushPull D=-250mm","PushPull Value=-250mm","PushPull Distance=-250mm"]){
      expect(readPushPullInput(parsed(raw),"m",false)).toEqual({kind:"ready",distance:-.25,extrude:false});
    }
    expect(readPushPullInput(parsed("PP Dist = -2 Mode=move"),"cm",true))
      .toEqual({kind:"ready",distance:-.02,extrude:false});
    expect(readPushPullInput(parsed("PushPull Dist=1 D=9 Value=8 Distance=7"),"m",true))
      .toEqual({kind:"ready",distance:1,extrude:true});
    for(const raw of ["PP Distance=0","PushPull -0.0","PP Value=NaN","PP D=unknown","PP Dist="])
      expect(readPushPullInput(parsed(raw),"m",true)).toMatchObject({kind:"invalid"});
  });
  it("takes at most one signed text reply, leaves empty input pending and revokes a stale pick",()=>{
    let current=true;
    const receive=createPushPullTextIntent("m",true,()=>current);
    expect(receive("")).toMatchObject({kind:"prompt"});
    expect(receive("Mode=Extend")).toMatchObject({kind:"prompt",extrude:false});
    expect(receive("D=0")).toMatchObject({kind:"invalid"});
    expect(receive("-500 mm")).toEqual({kind:"ready",distance:-.5,extrude:false});
    expect(receive("-500mm")).toEqual({kind:"stale"});
    const expired=createPushPullTextIntent("m",true,()=>current);
    current=false;
    expect(expired("1")).toEqual({kind:"stale"});
  });

  it.each([["-250mm","m"],["-25","cm"],["-0.25","m"]] as const)(
      "normalizes a signed distance before the ordinary face transaction (%s %s)",(value,units)=>{
        const command=parsed("PushPull Distance="+value+" Mode=Move");
        expect(readPushPullInput(command,units,true)).toEqual({kind:"ready",distance:-.25,extrude:false});
      },
    );
});

describe('Face owner admission',()=>{
  const a={meshId:"A",kind:"face"}, b={meshId:"B",kind:"face"};
  const exact={shellId:"A",archive:{version:"canonical"}};
  const mixed={scope:"mixed" as const,get:(id:string)=>id==="A"?exact:undefined};
  it("routes an independent ordinary mesh exactly as before",()=>{
    expect(rhinoFaceEditOwner(b,null)).toBe("ordinary");
  });
  it("routes exact A and ordinary B differently in the same mixed registry",()=>{
    expect(rhinoFaceEditOwner(a,mixed)).toBe("canonical");
    expect(rhinoFaceEditOwner(b,mixed)).toBe("ordinary");
  });
  it("preserves the existing exact-only owner and the guarded legacy exact family",()=>{
    expect(rhinoFaceEditOwner(a,{...mixed,scope:"exclusive"})).toBe("canonical");
    expect(rhinoFaceEditOwner(b,{...mixed,scope:"exclusive"})).toBe("ineligible");
    expect(rhinoFaceEditOwner(a,{get:()=>({...exact,archive:{version:4}})})).toBe("legacy-exact");
  });
  it("never routes an invalid or conflicting face projection to the legacy mesh tool",()=>{
    expect(rhinoFaceEditOwner(null,mixed)).toBe("no-face");
    expect(rhinoFaceEditOwner({...b,kind:"edge"},mixed)).toBe("no-face");
    expect(rhinoFaceEditOwner({...b,controlComponent:{}},mixed)).toBe("no-face");
    expect(rhinoFaceEditOwner(b,{scope:"mixed" as const,get:()=>exact})).toBe("ineligible");
  });

  const mesh = (id: string): TriMeshData => ({ id, name:id, layer:"Default", color:[1,1,1], positions:[], normals:[], indices:[], edges:[] });
  const pull = mesh("B");

  it("distinguishes current scene records, unselected/deleted records, clones, duplicate IDs and Blueprint previews", () => {
    const v1 = mesh("A");
    expect(sketchPullOwner(mixed,[v1,pull],v1)).toBe("exact");
    expect(sketchPullOwner(mixed,[v1,pull],pull)).toBe("ordinary");
    expect(sketchPullOwner({...mixed,scope:"exclusive"},[v1,pull],v1)).toBe("exact");
    expect(sketchPullOwner({...mixed,scope:"exclusive"},[v1,pull],pull)).toBe("denied");
    expect(sketchPullOwner(null,[pull],pull)).toBe("ordinary");
    expect(sketchPullOwner(mixed,[v1],pull)).toBe("denied");
    expect(sketchPullOwner(mixed,[v1,pull],{...pull})).toBe("denied");
    expect(sketchPullOwner(mixed,[pull,{...pull}],pull)).toBe("denied");
    const preview = {...pull, bakeSource: {nodeId:"source", portId:"result", itemIndex:0, revision:1}};
    expect(sketchPullOwner(null,[preview],preview)).toBe("denied");
  });

  it("fails closed in both profiles when the registry returns another shell for an otherwise current pick", () => {
    const conflict = {scope:"mixed" as const,get:()=>exact};
    expect(rhinoFaceEditOwner(b,conflict)).toBe("ineligible");
    expect(sketchPullOwner(conflict,[pull],pull)).toBe("denied");
  });
});
