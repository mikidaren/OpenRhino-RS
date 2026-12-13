import { beforeAll, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import init from "three/examples/jsm/libs/rhino3dm/rhino3dm.module.js";
import { readCompleteNative3dm } from "./nativeExchange";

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
  if(mode==="mixed")objects.add(poly.toNurbsCurve(),attr);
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
