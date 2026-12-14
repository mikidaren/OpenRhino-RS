import { expect, it } from "vitest";
import { parseDxfText, cadDocumentToScene } from "../cad/tomoCad";
import { serializeOpenRhinoProject, deserializeOpenRhinoProject } from "../core/projectIO";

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

it("resolves case variants before the visible-layer picker, block expansion and project save", () => {
  const table = [0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",
    0,"LAYER",2,"Line_A",70,5,62,3,
    0,"LAYER",2,"Axis",70,0,62,1,0,"ENDTAB",0,"ENDSEC",""].join("\n");
  const doc = parseDxfText(table + dxf);
  const includeLayers = doc.layers.filter(l=>l.visible && !l.frozen).map(l=>l.name);
  const picked = cadDocumentToScene(doc,{includeLayers});
  expect(picked.curves.map(c=>c.layer)).toEqual(["Axis"]);
  expect(doc.layers.find(l=>l.name==="Line_A")).toMatchObject({frozen:true,locked:true,entityCount:2});
  expect(cadDocumentToScene(doc,{includeLayers:["Line_A"]}).curves.map(c=>c.layer)).toEqual(["Line_A","Line_A"]);
  const reopened = deserializeOpenRhinoProject(serializeOpenRhinoProject({
    curves:picked.curves, layers:picked.layers.map(l=>({name:l.name,color:l.rgb})),
  }));
  expect(reopened.ok && reopened.project.curves).toMatchObject([
    {layer:"Axis",points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]},
  ]);
});

it("keeps exact matches when two declared layers differ only by case", () => {
  const table = [0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",
    0,"LAYER",2,"LINE_A",70,1,62,3,
    0,"LAYER",2,"Line_A",70,0,62,1,0,"ENDTAB",0,"ENDSEC",""].join("\n");
  const doc = parseDxfText(table + dxf);
  expect(cadDocumentToScene(doc,{includeLayers:["Line_A"]}).curves).toHaveLength(0);
  expect(cadDocumentToScene(doc,{includeLayers:["LINE_A"]}).curves).toHaveLength(2);
});

it("skips a third ambiguous spelling rather than inventing a visible layer", () => {
  const table = [0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",
    0,"LAYER",2,"Line_A",70,1,62,3,
    0,"LAYER",2,"LINE_A",70,0,62,1,0,"ENDTAB",0,"ENDSEC",""].join("\n");
  const doc = parseDxfText(table + dxf.replace("LINE_A","LiNe_A"));
  expect(cadDocumentToScene(doc).curves.map(c=>c.layer)).toEqual(["AXIS"]);
  expect(doc.layers.some(l=>l.name==="LiNe_A")).toBe(false);
  expect(doc.warnings.filter(w=>/ambiguous.*LiNe_A/i.test(w))).toHaveLength(1);
  expect(doc.layers.find(l=>l.name==="AXIS")).toMatchObject({visible:true,entityCount:1});
});
