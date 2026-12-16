import {expect,it} from "vitest";
import type {CanonicalBody} from "../../api/canonicalKernel";
import boxWitness from "../../api/canonicalBoxSideWitness.json";
import type {SubObjectSelection} from "../../types/blueprint";
import type {DocumentOwner as ExactOwner} from "./canonicalArchive";
import {classifyExactFaceSupport} from "./exactFaceSupport";
import piercedWitness from "./exactFaceSupportPiercedWitness.json";

// Exact #657 Rust receipts: local X -> world Y, local Y -> world Z, and local Z -> world X.
const body=boxWitness.before as unknown as CanonicalBody;
const faces=boxWitness.samples[0]!.reply.triangleFaceIds;
function ownerOf(graph:CanonicalBody,triangleFaceIds:string[]):ExactOwner {
  return {archive:{version:"canonical",body:graph},shellId:graph.shell.id,volume:144,triangleFaceIds};
}
const owner=ownerOf(body,faces);
function picked(target:ExactOwner,faceId:string,normal:readonly [number,number,number]):SubObjectSelection {
  return {kind:"face",meshId:target.shellId,triangleIndices:target.triangleFaceIds.flatMap((id,i)=>id===faceId?[i]:[]),
    normal:[...normal],centroid:[0,0,0],vertexIndices:[],area:1};
}

it.each([
  ["unchanged-opaque-panel-id",0,true,[0,1,0]],
  ["transport-box/face/x-",0,false,[0,-1,0]],
  ["transport-box/face/y+",1,true,[0,0,1]],
  ["transport-box/face/y-",1,false,[0,0,-1]],
  ["transport-box/face/z+",2,true,[1,0,0]],
  ["transport-box/face/z-",2,false,[-1,0,0]],
] as const)("classifies the exact support of %s, independent of table order",(faceId,axis,upper,normal)=>{
  const reordered=structuredClone(body);
  for (const table of [reordered.vertices,reordered.edges,reordered.coedges,reordered.loops,reordered.faces]) table.reverse();
  const exact=ownerOf(reordered,faces), original=structuredClone(exact);
  expect(classifyExactFaceSupport(exact,picked(exact,faceId,normal))).toEqual({faceId,axis,upper});
  expect(exact).toEqual(original);
});

it("rejects ambiguous triangulated picks or picks not owned by the same shell",()=>{
  const hit=picked(owner,"unchanged-opaque-panel-id",[0,1,0]);
  for (const wrong of [[],[0,hit.triangleIndices[0]!],[-1],[faces.length],[.5],[NaN]]) {
    expect(classifyExactFaceSupport(owner,{...hit,triangleIndices:wrong})).toBeUndefined();
  }
  expect(classifyExactFaceSupport(owner,{...hit,meshId:"neighbour"})).toBeUndefined();
  expect(classifyExactFaceSupport(owner,{...hit,kind:"edge"})).toBeUndefined();
  expect(classifyExactFaceSupport(owner,{...hit,controlComponent:{kind:"face",index:0}})).toBeUndefined();
  const bogus=ownerOf(body,["absent"]);
  expect(classifyExactFaceSupport(bogus,picked(bogus,"absent",[0,1,0]))).toBeUndefined();
});

it("rejects a wrong exterior normal and a top ID bound to the wrong support",()=>{
  const side="unchanged-opaque-panel-id", top=body.shell.topFace;
  expect(classifyExactFaceSupport(owner,picked(owner,side,[1,0,0]))).toBeUndefined();
  expect(classifyExactFaceSupport(owner,picked(owner,side,[0,-1,0]))).toBeUndefined();
  const wrongTop=ownerOf({...body,shell:{...body.shell,topFace:side}},faces);
  expect(classifyExactFaceSupport(wrongTop,picked(wrongTop,top,[1,0,0]))).toBeUndefined();
  expect(classifyExactFaceSupport(wrongTop,picked(wrongTop,side,[0,1,0]))).toBeUndefined();
});

it("rejects edited graph references, trapezoids, and genuine pierced geometry",()=>{
  const broken=structuredClone(body);
  broken.coedges[0]!.next=broken.coedges[0]!.id;
  expect(classifyExactFaceSupport(ownerOf(broken,faces),picked(owner,body.shell.topFace,[1,0,0]))).toBeUndefined();
  const trapezoid=boxWitness.nonBox as unknown as CanonicalBody;
  const wall=trapezoid.faces.find(f=>f.id.includes("/wall/"))!.id;
  const trapezoidOwner=ownerOf(trapezoid,[wall]);
  expect(classifyExactFaceSupport(trapezoidOwner,picked(trapezoidOwner,wall,[0,0,-1]))).toBeUndefined();
  const piercedBody=piercedWitness.body as unknown as CanonicalBody;
  const pierced=ownerOf(piercedBody,piercedWitness.triangleFaceIds);
  expect(piercedBody.loops.some(r=>r.inner)).toBe(true);
  expect(classifyExactFaceSupport(pierced,picked(pierced,piercedBody.shell.topFace,[0,0,1]))).toBeUndefined();
  const outerWall=piercedBody.faces.find(f=>f.id.includes("/wall/"))!.id;
  const hit=picked(pierced,outerWall,[0,-1,0]);
  expect(hit.triangleIndices.length).toBeGreaterThan(0);
  expect(classifyExactFaceSupport(pierced,hit)).toBeUndefined();
});
