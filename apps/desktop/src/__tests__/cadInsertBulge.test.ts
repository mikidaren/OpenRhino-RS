import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

it("maps a bulged door path from block space for reflected and stretched INSERTs", () => {
  const doc = parseDxfText([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,6,0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"DOOR",10,1,20,2,30,3,
    0,"LWPOLYLINE",8,"0",90,2,38,4,10,1,20,2,42,1,10,3,20,2,
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"INSERT",8,"MIRROR",2,"DOOR",10,5,20,6,30,7,41,-1,42,1,43,2,
    0,"INSERT",8,"STRETCH",2,"DOOR",10,5,20,6,30,7,41,2,42,3,43,2,50,90,
    0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  const { curves } = cadDocumentToScene(doc, { curveSegments: 16 });
  expect(curves.map(c => c.layer)).toEqual(["MIRROR","STRETCH"]);
  // Local arc midpoint (2,1,4) relative to the block base is (1,-1,1).
  for (const [i, x, y] of [[0,4,5], [1,8,8]]) {
    const points = curves[i].points;
    const mid = points[(points.length-1)/2];
    expect(mid.x).toBeCloseTo(x, 9);
    expect(mid.y).toBeCloseTo(y, 9);
    expect(points.every(p => p.z === 9)).toBe(true);
  }
  expect(doc.blocks.DOOR.entities[0].lwPlane).toBeUndefined();
});

it.each([[0,0,1], [8,0,0], [0,1,0], [16,0,0], [2,0,0]])(
  "keeps only planar legacy bulges (flags %i, vertex dz %i)", (flags, dz, count) => {
    const doc = parseDxfText([
      0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"BAY",
      0,"POLYLINE",70,flags,66,1,
      0,"VERTEX",10,0,20,0,30,2,42,1,0,"VERTEX",10,2,20,0,30,2+dz,0,"SEQEND",
      0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
      0,"INSERT",8,"PLAN",2,"BAY",10,10,20,3,30,1,41,-1,
      0,"ENDSEC",0,"EOF","",
    ].join("\n"));
    const { curves } = cadDocumentToScene(doc, { unitScaleOverride: 1, curveSegments: 16 });
    expect(curves).toHaveLength(count);
    expect(doc.layers.find(l => l.name === "PLAN")?.entityCount).toBe(count);
    if (count) {
      const points = curves[0].points;
      expect(points[(points.length-1)/2]).toEqual({x:9,y:2,z:3});
    } else expect(doc.warnings.join(" ")).toMatch(/Skipped unsupported POLYLINE/);
  },
);
