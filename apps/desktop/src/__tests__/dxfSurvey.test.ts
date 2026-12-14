import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

it.each([
  [21, 3937, "feet"],
  [22, 47244, "inches"],
  [23, 3937 / 3, "yards"],
  [24, 3937 / 5280, "miles"],
] as const)("imports US survey $INSUNITS=%i without treating coordinates as metres", (code, span, unit) => {
  const doc = parseDxfText([
    0, "SECTION", 2, "HEADER", 9, "$INSUNITS", 70, code, 0, "ENDSEC",
    0, "SECTION", 2, "ENTITIES", 0, "LINE", 8, "Site",
    10, 0, 20, 0, 11, span, 21, 0, 0, "ENDSEC", 0, "EOF",
  ].join("\n"));
  const scene = cadDocumentToScene(doc, { centerToOrigin: false });
  expect(scene.curves?.[0].points[1].x).toBeCloseTo(1200, 8);
  expect(doc.unitLabel).toBe("US survey " + unit);
});

it.each([
  [1, 0.0254], [2, 0.3048], [4, 0.001], [6, 1], [7, 1000], [21, 1200/3937],
])("uses the same 10 km XY centering threshold for $INSUNITS=%i", (code, scale) => {
  for (const [x,y,far] of [[40,3,false], [0,-40000,true], [40000,0,true]] as const) {
    const doc = parseDxfText([
      0,"SECTION",2,"HEADER",9,"$INSUNITS",70,code,0,"ENDSEC",
      0,"SECTION",2,"ENTITIES",0,"LINE",8,"Site",10,x/scale,20,y/scale,30,1.5/scale,
      11,(x+6)/scale,21,y/scale,31,1.5/scale,0,"ENDSEC",0,"EOF","",
    ].join("\n"));
    expect(doc.bounds.isGeoreferenced).toBe(far);
    const scene = cadDocumentToScene(doc, { centerToOrigin: doc.bounds.isGeoreferenced });
    const [a,b] = scene.curves[0].points;
    expect(a.x).toBeCloseTo(far ? -3 : x, 8);
    expect(b.x).toBeCloseTo(far ? 3 : x+6, 8);
    expect(a.y).toBeCloseTo(far ? 0 : y, 8);
    expect(a.z).toBeCloseTo(far ? 0 : 1.5, 8);
    expect(scene.originOffset[0]).toBeCloseTo(far ? (x+3)/scale : 0, 8);
  }
});
