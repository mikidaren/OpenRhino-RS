import { BOOLEAN_OPS } from "../constants";
import { expect,it } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import { meshCsg } from "../../core/geometry/meshCsg";
import { captureBooleanPair, verifiedSolidBooleanResult } from "./booleanPair";
import { triangleMetrics } from "../../core/geometry/triangleMetrics";
import { hasClosedTriangleShell } from "../../core/meshVolumeGate";
import { MeshCsgEmptyResult } from "../../core/geometry/meshCsgEmpty";
import type { MeshTargetScope } from "./meshTargets";
const base={...makeBox(2,3,4,{x:0,y:0,z:0}),id:"z"};
const tool={...makeBox(2,6,8,{x:1,y:0,z:0}),id:"a"};
const keep={...base,id:"keep"};
function scene():MeshTargetScope {
  return {session:{},revision:1,mixed:false,blocked:new Set(),selectedMeshIds:["a","z"],
    sceneMeshes:[base,keep,tool],groups:[],instances:[{objectIds:["keep"]}],
    history:new Map(),layers:[],previews:[]};
}
it("preserves scene roles independently of click order, object name or ID",()=>{
  const s=scene();
  for(const [items,expected] of [[[base,keep,tool],[-1,0]],[[tool,keep,base],[0,2]]] as const){
    const pair=captureBooleanPair({...s,sceneMeshes:[...items]})!;
    const xs=meshCsg("Difference",pair.a,pair.b).positions.map(p=>p[0]);
    expect([Math.min(...xs),Math.max(...xs)]).toEqual(expected);
  }
});
it("protects either operand, rejects extras and revalidates the pair before publication",()=>{
  const s=scene(),pair=captureBooleanPair(s)!;
  for(const update of [{instances:[{objectIds:["a"]}]},{history:new Map([["z","keep"]])},
    {history:new Map([["keep","a"]])},{selectedMeshIds:["z","z"]},
    {instances:[],selectedMeshIds:["z","a","keep"]},{selectedMeshIds:["z"]}])
    expect(captureBooleanPair({...s,...update})).toBeNull();
  for(const update of [{session:{}},{revision:2},{instances:[],selectedMeshIds:["z","keep"]},
    {blocked:new Set(["a"])},{history:new Map([["a","z"]])}])
    expect(pair.matches({...s,...update})).toBe(false);
});

it("publishes a closed box cut but never publishes its nonconforming second cut after reload",()=>{
  const firstBox=makeBox(2,2,2,{x:1,y:1,z:1}), tool=makeBox(2,2,2,{x:2,y:2,z:2});
  const first=verifiedSolidBooleanResult(meshCsg("Difference",firstBox,tool))!;
  expect(hasClosedTriangleShell(first)).toBe(true);
  expect(triangleMetrics(first.positions,first.indices).signedVolume).toBeCloseTo(7,10);
  const reopened: typeof first=JSON.parse(JSON.stringify(first));
  const incompatible=meshCsg("Difference",reopened,makeBox(1,1,2,{x:0,y:0,z:2}));
  expect(triangleMetrics(incompatible.positions,incompatible.indices).signedVolume).toBeCloseTo(6.75,10);
  expect(verifiedSolidBooleanResult(incompatible)).toBeNull();
  expect(reopened).toEqual(first);
});

it("still publishes a positive seam-conformed box, not an inverted or incomplete shell",()=>{
  const target=makeBox(2,3,4,{x:0,y:0,z:0}), tool=makeBox(2,3,4,{x:1,y:0,z:0});
  const raw=meshCsg("Difference",target,tool);
  const repaired=verifiedSolidBooleanResult(raw)!;
  expect(triangleMetrics(repaired.positions,repaired.indices).signedVolume).toBeCloseTo(12,10);
  expect(verifiedSolidBooleanResult({...repaired,indices:repaired.indices.slice(3)})).toBeNull();
  const inward=repaired.indices.map((v,i,indices)=>i%3===1?indices[i+1]:i%3===2?indices[i-1]:v);
  expect(hasClosedTriangleShell({...repaired,indices:inward})).toBe(true);
  expect(verifiedSolidBooleanResult({...repaired,indices:inward})).toBeNull();
});

it("distinguishes genuinely empty solid operations from an invalid input with no usable faces",()=>{
  const inside=makeBox(2,2,2,{x:0,y:0,z:0}), containing=makeBox(4,4,4,{x:0,y:0,z:0});
  const disjoint=makeBox(2,2,2,{x:10,y:0,z:0});
  expect(()=>meshCsg("Difference",inside,containing)).toThrow(MeshCsgEmptyResult);
  expect(()=>meshCsg("Intersection",inside,disjoint)).toThrow(MeshCsgEmptyResult);
  const invalid={...inside,positions:inside.positions.map(()=>[0,0,0] as [number,number,number])};
  expect(()=>meshCsg("Difference",invalid,containing)).toThrow(/empty or invalid/);
  expect(()=>meshCsg("Difference",invalid,containing)).not.toThrow(MeshCsgEmptyResult);
});

it("BooleanUnion produces one closed outward shell from the current verified solver, not the legacy preview",()=>{
  const a={...makeBox(2,2,2,{x:0,y:0,z:0}),id:"union-a"};
  const b={...makeBox(2,2,2,{x:1,y:0,z:0}),id:"union-b"};
  const originals=structuredClone([a,b]);
  const scope={...scene(),sceneMeshes:[a,b],selectedMeshIds:[b.id,a.id],instances:[]};
  const pair=captureBooleanPair(scope);
  expect(pair).not.toBeNull();
  const op=BOOLEAN_OPS.BooleanUnion;
  expect(op).toBe("Union");
  expect(BOOLEAN_OPS.MeshBooleanUnion).toBeUndefined();
  const result=verifiedSolidBooleanResult(meshCsg(op!,pair!.a,pair!.b));
  expect(result).not.toBeNull();
  expect(hasClosedTriangleShell(result!)).toBe(true);
  expect(triangleMetrics(result!.positions,result!.indices).signedVolume).toBeCloseTo(12,10);
  expect([a,b]).toEqual(originals);
  expect(pair!.matches({...scope,revision:scope.revision+1})).toBe(false);
});
