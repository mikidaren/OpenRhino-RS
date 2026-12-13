import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

function pair(nx: number, ny: number, nz: number) {
  const fields = [8,"SITE",10,3000,20,1500,30,450,40,300,210,nx,220,ny,230,nz];
  const data = [0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",0,"ARC",...fields,50,0,51,90,
    0,"CIRCLE",...fields,0,"ENDSEC",0,"EOF",""].join("\n");
  return cadDocumentToScene(parseDxfText(data)).curves;
}

it.each([
  [0,0,1, [3.3,1.5,0.45], [3,1.8,0.45]],
  [0,0,-1, [-3.3,1.5,-0.45], [-3,1.8,-0.45]],
  [0,-1,0, [3.3,-0.45,1.5], [3,-0.45,1.8]],
] as const)("maps ARC and CIRCLE center and axes for normal %s,%s,%s", (x,y,z,start,end) => {
  const [arc, circle] = pair(x,y,z);
  expect([arc.kind,circle.kind]).toEqual(["Arc","Circle"]);
  for (const curve of [arc,circle]) {
    expect(curve.layer).toBe("SITE");
    const a = curve.points[0];
    const b = curve.points[(curve.points.length-1)/(curve.closed ? 4 : 1)];
    [a.x,a.y,a.z].forEach((value,i) => expect(value).toBeCloseTo(start[i],10));
    [b.x,b.y,b.z].forEach((value,i) => expect(value).toBeCloseTo(end[i],10));
  }
});
