import { expect,it } from "vitest";
import { cadDocumentToScene,parseDxfText } from "../cad/tomoCad";

it("does not count collinear surface records as selectable geometry or hide their valid neighbors",()=>{
  const doc = parseDxfText([0,"SECTION",2,"ENTITIES",
    0,"3DFACE",8,"EMPTY",10,0,20,0,11,1,21,0,12,2,22,0,13,2,23,0,
    0,"3DFACE",8,"AXIS",10,0,20,0,11,1,21,0,12,0,22,1,13,0,23,1,
    0,"ENDSEC",0,"EOF",""].join("\n"));
  const count = (name:string) => doc.layers.find(layer => layer.name === name)?.entityCount;
  expect(count("EMPTY")).toBe(0);
  expect(count("AXIS")).toBe(1);
  expect(cadDocumentToScene(doc,{includeLayers:["EMPTY"]}).meshes).toEqual([]);
  expect(cadDocumentToScene(doc).meshes.map(m=>m.layer)).toEqual(["AXIS"]);
});
