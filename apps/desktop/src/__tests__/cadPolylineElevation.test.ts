import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

function landing(flags: number, elevation: number, z: number) {
  const dxf = [
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"POLYLINE",8,"LANDING",66,1,10,0,20,0,30,elevation,70,flags,
    0,"VERTEX",10,0,20,0,30,0,
    0,"VERTEX",10,9000,20,0,30,z,
    0,"VERTEX",10,9000,20,300,30,z,
    0,"VERTEX",10,0,20,300,30,0,0,"SEQEND",0,"ENDSEC",0,"EOF","",
  ].join("\n");
  return cadDocumentToScene(parseDxfText(dxf)).curves[0];
}

it("preserves 2D POLYLINE header elevation on a narrow closed landing", () => {
  for (const mm of [2000, -450]) {
    const curve = landing(1, mm, 0);
    expect(curve).toMatchObject({layer:"LANDING",closed:true});
    expect(curve.points[2]).toEqual({x:9,y:0.3,z:mm/1000});
    expect(curve.points.every(p => p.z === mm/1000)).toBe(true);
  }
});

it("keeps individual 3D POLYLINE levels and legacy vertex-only elevations", () => {
  for (const flags of [9,1]) {
    const curve = landing(flags, flags === 9 ? 2000 : 0, 450);
    expect(curve.points.slice(0,4).map(p => p.z)).toEqual([0,0.45,0.45,0]);
  }
});
