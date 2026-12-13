import { expect, it } from "vitest";
import { parseDxfText, cadDocumentToScene } from "../cad/tomoCad";

const dxf = [
  0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
  0,"SECTION",2,"BLOCKS",
  0,"BLOCK",2,"UNUSED",0,"LINE",8,"UNUSED_LAYER",10,0,20,0,11,10,21,0,0,"ENDBLK",
  0,"BLOCK",2,"UNIT",0,"LINE",8,"LINE_A",10,0,20,0,11,1000,21,0,0,"ENDBLK",
  0,"BLOCK",2,"PAIR",0,"INSERT",8,"P",2,"UNIT",10,0,20,0,
  0,"INSERT",8,"P",2,"UNIT",10,0,20,1000,0,"ENDBLK",0,"ENDSEC",
  0,"SECTION",2,"ENTITIES",0,"INSERT",8,"PLANS",2,"PAIR",10,2000,20,4000,
  0,"LINE",8,"AXIS",10,0,20,0,11,1000,21,0,0,"ENDSEC",0,"EOF","",
].join("\n");

it("offers only reachable undeclared block layers to the picker and respects exclusion", () => {
  const doc = parseDxfText(dxf);
  expect(doc.entityCount).toBe(2);
  const layers = doc.layers.map(l => l.name);
  expect(layers).not.toContain("UNUSED_LAYER");
  expect(doc.layers.find(l=>l.name==="LINE_A")).toMatchObject({visible:true,entityCount:2});
  const scene = cadDocumentToScene(doc, {includeLayers:layers});
  expect(scene.curves.map(c=>c.layer)).toEqual(["LINE_A","LINE_A","AXIS"]);
  expect(scene.curves[0].points).toEqual([{x:2,y:4,z:0},{x:3,y:4,z:0}]);
  const without = cadDocumentToScene(doc,{includeLayers:layers.filter(l=>l!=="LINE_A")});
  expect(without.curves.map(c=>c.layer)).toEqual(["AXIS"]);
});

it("does not reset a declared frozen layer when counting its block members", () => {
  const table = [0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",0,"LAYER",2,"LINE_A",
    70,1,62,3,0,"ENDTAB",0,"ENDSEC",""].join("\n");
  const doc = parseDxfText(table + dxf);
  expect(doc.layers.filter(l=>l.name==="LINE_A")).toMatchObject([
    {frozen:true,aciColor:3,entityCount:2},
  ]);
});
