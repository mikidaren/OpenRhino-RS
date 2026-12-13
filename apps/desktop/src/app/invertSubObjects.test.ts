import {expect,it} from "vitest";
import {resolveCommandInput} from "../rhino/commands";
it("recognizes the distinct native command, never whole-object Invert",()=>{
  expect(resolveCommandInput("InvertSubObjects")?.spec.name).toBe("InvertSubObjects");
});

import {createSubDBoxCage} from "../core/geometry/subd";
import type {SubDComponent,SubObjectSelection} from "../types/blueprint";
import {invertSubObjects} from "./invertSubObjects";
const box = createSubDBoxCage();
const live = (id:string) => ["a","b"].includes(id) ? box : undefined;
const pick = (c:SubDComponent,meshId="a"):SubObjectSelection => ({
  meshId,kind:c.kind,controlComponent:c,triangleIndices:[9999],vertexIndices:[9999],normal:[0,0,1],centroid:[0,0,0],area:0,
});
const face=pick({kind:"face",index:0});
const vertex=pick({kind:"vertex",index:2},"b");
const [x,y]=box.faces[0]!;
const edge=pick({kind:"edge",vertices:[y!,x!]});
function invert(items:SubObjectSelection[]) {
  const result=invertSubObjects(items,live);
  if(typeof result==="string") throw Error(result);
  return result;
}
it("inverts each cage and type independently, without dirtying geometry",()=>{
  const before=JSON.stringify(box);
  const result=invert([face,edge,vertex,vertex]);
  expect(result.filter(p=>p.meshId==="a"&&p.kind==="face")).toHaveLength(5);
  expect(result.filter(p=>p.meshId==="a"&&p.kind==="edge")).toHaveLength(11);
  expect(result.filter(p=>p.meshId==="b"&&p.kind==="vertex")).toHaveLength(7);
  expect(result).toHaveLength(23);
  expect(result.every(p=>p.kind==="face"?p.triangleIndices.length>0:!!p.controlPath?.length)).toBe(true);
  const restored=invert(result);
  expect(restored.map(p=>p.kind)).toEqual(["face","edge","vertex"]);
  expect(restored[0]!.controlComponent).toEqual(face.controlComponent);
  expect(restored[2]!.controlComponent).toEqual(vertex.controlComponent);
  expect(restored[1]!.controlComponent).toEqual({kind:"edge",vertices:[x,y].sort((a,b)=>a!-b!)});
  expect(JSON.stringify(box)).toBe(before);
});
it("allows a complete selection to invert to empty",()=>{
  expect(invert([...invert([face]),face])).toEqual([]);
});
it("rejects stale, hidden, preview and render-only picks atomically",()=>{
  for (const bad of [pick({kind:"face",index:88}),pick({kind:"edge",vertices:[x!,x!]}),pick({kind:"vertex",index:9999}),
    {...face,meshId:"hidden"},{...edge,chainSeed:true},{...face,controlComponent:undefined}]) {
    expect(typeof invertSubObjects([vertex,bad],live)).toBe("string");
  }
  expect(typeof invertSubObjects([],live)).toBe("string");
});
