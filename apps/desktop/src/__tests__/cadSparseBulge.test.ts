import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

// @ts-expect-error -- Vite ?raw import, shared with tomo-cad's DXF reader test
import landing from "../../../../crates/tomo-cad/tests/fixtures/landing.dxf?raw";

// @ts-expect-error -- shared DXF fixture imported by Vite
import oriented from "../../../../crates/tomo-cad/tests/fixtures/lw-ocs.dxf?raw";

function drawing(first: number[], last: number[]) {
  return parseDxfText([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"LWPOLYLINE",8,"PLAZA",90,4,70,1,38,450,
    10,0,20,0,...first,10,6000,20,0,40,0,41,0,42,1,
    10,6000,20,3000,10,0,20,3000,...last,0,"ENDSEC",0,"EOF","",
  ].join("\n"));
}

it("keeps a sparse LWPOLYLINE bulge on the outgoing second edge", () => {
  const doc = drawing([],[]);
  expect(doc.entities[0].vertices?.map(v=>v.bulge)).toEqual([0,1,0,0]);
  const [ring] = cadDocumentToScene(doc).curves;
  expect(ring).toMatchObject({closed:true,layer:"PLAZA"});
  expect(ring.points[1]).toEqual({x:6,y:0,z:.45});
  expect(ring.points).toContainEqual({x:7.5,y:1.5,z:.45});
  expect(ring.points.every(p=>p.y>=0 && p.z===.45)).toBe(true);
  expect(ring.points[ring.points.length-1]).toEqual(ring.points[0]);
});

it("keeps explicit zero and signed closing bulges on their own vertices", () => {
  const doc = drawing([42,0],[42,-.5]);
  expect(doc.entities[0].vertices?.map(v=>v.bulge)).toEqual([0,1,0,-.5]);
});

it("matches signed minor, semicircle and major landing arcs at +450 mm", () => {
  const { curves } = cadDocumentToScene(parseDxfText(landing), { curveSegments: 16 });
  expect(curves).toHaveLength(6);
  // For a 4 m chord the signed midpoint offset is -2 * bulge.
  [0.5, -0.5, 1, -1, 2, -2].forEach((b, i) => {
    const { points } = curves[i];
    const y = 10 * i;
    expect(points).toHaveLength(17);
    expect(points[0]).toEqual({x: 0, y, z: .45});
    expect(points[16]).toEqual({x: 4, y, z: .45});
    expect(points[8].x).toBeCloseTo(2, 10);
    expect(points[8].y).toBeCloseTo(y - 2 * b, 10);
    expect(points.every(p => p.z === .45)).toBe(true);
  });
});

it("places both signed arcs and the straight tail in the elevated OCS", () => {
  const doc = parseDxfText(oriented);
  expect(doc.bounds.min[0]).toBe(-10000);
  expect(doc.bounds.min[2]).toBe(-500);
  const { curves } = cadDocumentToScene(doc, { curveSegments: 16 });
  expect(curves.map(c => c.points.length)).toEqual([34, 34, 34]);
  for (const [i,x,y] of [[0,1,3], [8,3,1], [16,5,3], [24,7,5], [32,9,3], [33,10,3]]) {
    const expected = [[x,y,.5], [-x,y,-.5], [-x,.3-.8*y,.4+.6*y]];
    curves.forEach(({ points }, k) => {
      const p = points[i];
      [p.x,p.y,p.z].forEach((a,j) => expect(a).toBeCloseTo(expected[k][j], 10));
    });
  }
});

it("maps the elevated arc before rotating and translating a block member", () => {
  const doc = parseDxfText([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,6,0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"A",10,-1,20,3,30,-.5,
    0,"LWPOLYLINE",90,2,38,.5,10,1,20,3,42,1,10,5,20,3,230,-1,
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"INSERT",2,"A",10,10,20,20,30,30,50,90,0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  const [c] = cadDocumentToScene(doc, {curveSegments:16}).curves;
  expect(c.points[0]).toEqual({x:10,y:20,z:30});
  expect(c.points[8]).toEqual({x:12,y:18,z:30});
  expect(c.points[16]).toEqual({x:10,y:16,z:30});
});

it("rejects ambiguous non-XY vertex heights and invalid extrusion directions", () => {
  const source = oriented.replace(/\r/g, "");
  expect(() => parseDxfText(source.replace(/38\n500/g, "38\nNaN"))).toThrow(/elevation/);
  for (const replacement of ["230\n0", "230\n-1\n30\n3", "210\n1"]) {
    expect(() => parseDxfText(source.replace("230\n-1", replacement))).toThrow(/LWPOLYLINE/);
  }
});
