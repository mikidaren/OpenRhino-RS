import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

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
