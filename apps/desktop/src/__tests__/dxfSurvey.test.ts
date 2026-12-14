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
