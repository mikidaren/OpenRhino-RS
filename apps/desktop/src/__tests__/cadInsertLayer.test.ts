import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

const doc = parseDxfText([
  0,"SECTION",2,"BLOCKS",
  0,"BLOCK",2,"LEAF",
  0,"LINE",8,"0",10,0,20,0,11,1,21,0,
  0,"LINE",8,"MARK",10,0,20,1,11,1,21,1,0,"ENDBLK",
  0,"BLOCK",2,"PAIR",0,"INSERT",8,"0",2,"LEAF",10,0,20,0,
  0,"INSERT",8,"INNER",2,"LEAF",10,5,20,0,0,"ENDBLK",0,"ENDSEC",
  0,"SECTION",2,"ENTITIES",
  0,"INSERT",8,"SITE",2,"PAIR",10,0,20,0,
  0,"INSERT",8,"OTHER",2,"PAIR",10,20,20,0,
  0,"LINE",8,"0",10,0,20,5,11,1,21,5,
  0,"ENDSEC",0,"EOF","",
].join("\n"));

it("inherits through nested layer 0 but stops at named inserts and named leaves", () => {
  expect(cadDocumentToScene(doc).curves.map(c=>c.layer)).toEqual([
    "SITE","MARK","INNER","MARK","OTHER","MARK","INNER","MARK","0",
  ]);
  expect(doc.blocks.LEAF.entities[0].layer).toBe("0");
});

it("counts effective layers for each reference and filters only their own curves", () => {
  const counts = Object.fromEntries(doc.layers.map(l=>[l.name,l.entityCount]));
  expect(counts).toEqual({SITE:1,OTHER:1,INNER:2,MARK:4,"0":1});
  for(const [layer,count] of Object.entries(counts)) {
    const scene = cadDocumentToScene(doc,{includeLayers:[layer]});
    expect(scene.curves.map(c=>c.layer)).toEqual(Array(count).fill(layer));
  }
});

it("resolves mixed-case block references in both layer counts and nested geometry", () => {
  const drawing = parseDxfText([
    0,"SECTION",2,"BLOCKS",
    0,"BLOCK",2,"Door",0,"LINE",8,"0",10,0,20,0,11,1,21,0,0,"ENDBLK",
    0,"BLOCK",2,"Unit",0,"INSERT",8,"0",2,"DOOR",0,"ENDBLK",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",0,"INSERT",8,"PLAN",2,"unit",0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  expect(drawing.layers.find(l => l.name === "PLAN")?.entityCount).toBe(1);
  expect(cadDocumentToScene(drawing).curves.map(c => c.layer)).toEqual(["PLAN"]);
});
