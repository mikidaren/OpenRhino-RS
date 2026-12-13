import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

it("rotates the implicit XY arc axes with a block about its nonzero origin", () => {
  const dxf = [
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"LANDING",10,1000,20,2000,30,100,
    0,"LINE",8,"MARK",10,1000,20,2000,30,100,11,2500,21,2000,31,250,
    0,"ARC",8,"0",10,2500,20,2500,30,250,40,500,50,-90,51,0,
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"INSERT",8,"SITE",2,"LANDING",10,6000,20,3000,30,450,50,90,
    0,"ENDSEC",0,"EOF","",
  ].join("\n");
  const [line,arc]=cadDocumentToScene(parseDxfText(dxf)).curves;
  expect(line.points).toEqual([{x:6,y:3,z:.45},{x:6,y:4.5,z:.6}]);
  expect(arc.points[0]).toEqual(line.points[1]);
  expect(arc.points[arc.points.length-1]).toEqual({x:5.5,y:5,z:.6});
  const mid=arc.points[(arc.points.length-1)/2];
  expect(mid.x).toBeCloseTo(5.5+Math.SQRT1_2/2,9);
  expect(mid.y).toBeCloseTo(4.5+Math.SQRT1_2/2,9);
});
