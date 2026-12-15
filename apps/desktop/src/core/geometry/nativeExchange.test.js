import { packNative, unpackNative } from "./nativeTransfer";
import { beforeAll, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import init from "three/examples/jsm/libs/rhino3dm/rhino3dm.module.js";
import { readCompleteNative3dm, readImportableNative3dm } from "./nativeExchange";
import { makeMesh } from "./cadIoImport";

let sdk;
beforeAll(async () => {
  sdk = await init({wasmBinary:readFileSync("node_modules/three/examples/jsm/libs/rhino3dm/rhino3dm.wasm")});
});

// Generate native v8 bytes in memory, not TOMO exchange files.
function sample(mode) {
  const r=sdk, doc=new r.File3dm(), layer=new r.Layer(), attr=new r.ObjectAttributes();
  layer.name="幕墙";
  attr.layerIndex=doc.layers().add(layer);
  doc.settings().modelUnitSystem=mode==="units"?r.UnitSystem.None:r.UnitSystem.Millimeters;
  const points=[[0,0,0],[4000,0,0],[4000,2000,500],[0,2000,500]];
  if(mode==="warped")points[3][2]+=50;
  if(mode==="concave")points[1]=[1000,1000,250];
  if(mode==="farCurves") for(const p of points)p[0]+=500000010;
  const mesh=new r.Mesh(), poly=new r.Polyline(4);
  for(const [x,y,z] of points){
    poly.add(x,y,z);
    mesh.vertices().add(x+(mode==="far"?500000000:mode==="near"?4190000:mode==="threshold"?4191000:0),y,z);
  }
  mesh.faces().addQuadFace(0,1,2,3);
  const objects=doc.objects();
  objects.add(new r.LineCurve(points[0],points[1]),attr);
  objects.add(poly.toPolylineCurve(),attr);
  if(mode!=="farCurves")objects.add(mesh,attr);
  if(mode==="mixed"||mode==="warped")objects.add(poly.toNurbsCurve(),attr);
  const options=new r.File3dmWriteOptions();
  options.version=8;
  const bytes=doc.toByteArrayOptions(options);
  doc.delete();
  return bytes;
}

it("imports v8 geometry on its Chinese layer in metres",()=>{
  const {curves,meshes}=readCompleteNative3dm(sdk,sample()).candidate;
  expect(curves.map(c=>c.kind)).toEqual(["Line","Polyline"]);
  expect([...curves,...meshes].map(o=>o.layer)).toEqual(["幕墙","幕墙","幕墙"]);
  expect(curves[0].points[1].x).toBe(4);
  expect(curves[1].points[2].z).toBe(.5);
  expect(meshes[0].positions[2]).toEqual([4,2,.5]);
  const far=readCompleteNative3dm(sdk,sample("farCurves")).candidate.curves;
  for(const curve of far)expect(curve.points[0].x).toBe(500000.01);
  expect(readCompleteNative3dm(sdk,sample("near")).candidate.meshes[0].positions[1][0]).toBe(4194);
  expect(()=>readCompleteNative3dm(sdk,sample("threshold"))).toThrow(/precision/);
  expect(meshes[0].indices).toEqual([0,1,2,0,2,3]);
});
it.each([["mixed",/NurbsCurve/],["units",/model units/],["far",/precision/]])(
  "rejects the entire %s file", (mode,message)=>{
    expect(()=>readCompleteNative3dm(sdk,sample(mode))).toThrow(message);
  });
it("rejects an oversized object table before enumerating it",()=>{
  const doc=sdk.File3dm.fromByteArray(sample());
  doc.objects=()=>({count:5001,delete(){}});
  const api={...sdk,File3dm:{fromByteArray:()=>doc}};
  expect(()=>readCompleteNative3dm(api,new Uint8Array())).toThrow(/Object limit/);
});

it("keeps shared edges, diagonals and high vertex IDs distinct on a dense v8 grid",()=>{
  const doc=new sdk.File3dm(), layer=new sdk.Layer(), attr=new sdk.ObjectAttributes();
  const mesh=new sdk.Mesh(), v=mesh.vertices(), f=mesh.faces(), n=256;
  layer.name="Roof";
  attr.layerIndex=doc.layers().add(layer);
  doc.settings().modelUnitSystem=sdk.UnitSystem.Millimeters;
  for(let y=0;y<=n;y++)for(let x=0;x<=n;x++)v.add(x*100,y*100,0);
  for(let y=0;y<n;y++)for(let x=0;x<n;x++){
    const i=y*(n+1)+x;
    f.addQuadFace(i,i+1,i+n+2,i+n+1);
  }
  doc.objects().add(mesh,attr);
  const options=new sdk.File3dmWriteOptions();
  options.version=8;
  const bytes=doc.toByteArrayOptions(options);
  for(const h of [options,f,v,mesh,attr,layer,doc])h.delete();
  const original=readCompleteNative3dm(sdk,bytes);
  const packet=packNative(original);
  const m=unpackNative(structuredClone(packet.plan,{transfer:packet.transfer})).candidate.meshes[0];
  expect(m.indices.at(-1)).toBeGreaterThan(65535);
  expect(m.indices.at(-1)).toBe(original.candidate.meshes[0].indices.at(-1));
  expect(m.edges.length).toBe(2*(2*n*(n+1)+n*n));
  expect(m.indices.length).toBe(6*n*n);
  expect(m.edges.slice(-2)).toEqual([[25.6,25.6,0],[25.5,25.6,0]]);
  expect(m.positions.at(-1)).toEqual([25.6,25.6,0]);
});

it("preserves area weighting on folded mesh faces and fallback on isolated vertices", () => {
  const positions = [[0,0,0],[1,0,0],[0,3,0],[0,0,4],[8,8,8]];
  const m = makeMesh("fold", "Roof", positions, [0,1,2, 1,0,3, 2,2,2]);
  expect(m.normals[0][1]).toBeCloseTo(0.8, 14);
  expect(m.normals[0][2]).toBeCloseTo(0.6, 14);
  expect(m.normals[1]).toEqual(m.normals[0]);
  expect(m.normals.slice(2)).toEqual([[0,0,1],[0,1,0],[0,0,1]]);
});

it("keeps generic CAD input isolated and filters invalid triangles", () => {
  const p = [[0,0,0],[1,0,0],[0,1,0]], faces = [0,1,2,0,1,3,1];
  const m = makeMesh("shared", "Roof", p, faces);
  p[0][0] = 10;
  faces[0] = 2;
  expect(m.positions[0]).toEqual([0,0,0]);
  expect(m.indices).toEqual([0,1,2]);
  m.positions[0][0] = 20;
  expect(m.edges[0]).toEqual([0,0,0]);
});

it("uses the interior BD diagonal on a sloped concave v8 quad",()=>{
  expect(readCompleteNative3dm(sdk,sample("concave")).candidate.meshes[0].indices)
    .toEqual([0,1,3,1,2,3]);
});
it("identifies the warped face separately from the unmapped curve",()=>{
  expect(()=>readCompleteNative3dm(sdk,sample("warped")))
    .toThrow(/#3 Mesh: face index 0: Non-planar quad; #4 NurbsCurve: No editable mapping/);
});

it("transfers dense tuples once without rounding or aliasing model arrays", () => {
  const plan = readCompleteNative3dm(sdk,sample());
  const mesh = plan.candidate.meshes[0];
  const copy = structuredClone(mesh);
  copy.id = "second";
  copy.positions[0][0] = 40000000.125;
  copy.normals[0][0] = 1/3;
  copy.edges[0][1] = -0;
  plan.candidate.meshes.push(copy);
  const packet = packNative(plan);
  const received = structuredClone(packet.plan,{transfer:packet.transfer});
  expect(packet.transfer.map(a=>a.byteLength)).toEqual([0,0]);
  expect(() => unpackNative(packet.plan)).toThrow();
  const result = unpackNative(received);
  expect(result).toStrictEqual(plan);
  result.candidate.meshes[1].positions[0][0] = 0;
  expect(copy.positions[0][0]).toBe(40000000.125);
  expect(() => packNative({...plan,status:"partial"})).toThrow();
  const m = received.candidate.meshes[0];
  m.indices[0] = 999999;
  expect(() => unpackNative(received)).toThrow(/index/);
  m.indices[0] = 0;
  m.positions[0] = NaN;
  expect(() => unpackNative(received)).toThrow(/coordinate/);
  m.positions = m.positions.subarray(1);
  expect(() => unpackNative(received)).toThrow(/buffer/);
});

it("offers a mixed native model only with the exact supported geometry and a skip reason",()=>{
  const plan=readImportableNative3dm(sdk,sample("mixed"),true);
  expect(plan.status).toBe("partial");
  expect(plan.skipped).toEqual([expect.objectContaining({type:"NurbsCurve",safeToOmit:true})]);
  const packet=packNative(plan);
  const proposed=unpackNative(structuredClone(packet.plan,{transfer:packet.transfer}));
  expect(proposed).toStrictEqual(plan);
  expect(proposed.candidate.curves.map(c=>c.kind)).toEqual(["Line","Polyline"]);
  expect(proposed.candidate.meshes[0].positions[2]).toEqual([4,2,.5]);
});
it("still vetoes unsafe nonempty candidates even when partial import is allowed",()=>{
  expect(()=>readImportableNative3dm(sdk,sample("warped"),true)).toThrow(/Non-planar quad/);
  expect(()=>readImportableNative3dm(sdk,sample("far"),true)).toThrow(/precision/);
});
