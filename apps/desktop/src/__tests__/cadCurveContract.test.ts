import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

const dxf = [
  0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
  0,"LINE",8,"GRID",10,0,20,0,30,0,11,6000,21,0,31,0,
  0,"POLYLINE",8,"OPEN",66,1,70,8,
  0,"VERTEX",8,"OPEN",10,0,20,0,30,0,
  0,"VERTEX",8,"OPEN",10,500,20,0,30,100,
  0,"VERTEX",8,"OPEN",10,500,20,400,30,100,0,"SEQEND",
  0,"LWPOLYLINE",8,"CLOSED",90,4,70,1,10,0,20,0,10,6000,20,0,10,6000,20,3000,10,0,20,3000,
  0,"ENDSEC",0,"EOF","",
].join("\n");

it("publishes DXF curve points as real viewport Vec3 values in metres", () => {
  const {curves} = cadDocumentToScene(parseDxfText(dxf));
  expect(curves.map(c=>[c.kind,c.layer,c.closed])).toEqual([
    ["Line","GRID",false],["Polyline","OPEN",false],["Polyline","CLOSED",true],
  ]);
  expect(curves[0].points).toEqual([{x:0,y:0,z:0},{x:6,y:0,z:0}]);
  expect(curves[1].points[1]).toEqual({x:0.5,y:0,z:0.1});
  expect(curves[2].points[2]).toEqual({x:6,y:3,z:0});
  for (const {points} of curves) for (const p of points) {
    expect(Array.isArray(p)).toBe(false);
    expect([p.x,p.y,p.z].every(Number.isFinite)).toBe(true);
  }
});

it.each([[8, 1_000_000], [9, 1_000]])("imports a one-inch detail in INSUNITS %i at 25.4 mm", (units, length) => {
  const detail = [
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,units,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"LINE",8,"DETAIL",10,0,20,0,11,length,21,0,0,"ENDSEC",0,"EOF","",
  ].join("\n");
  const { curves } = cadDocumentToScene(parseDxfText(detail));
  expect(curves[0].points[1].x).toBeCloseTo(0.0254, 12);
});
