import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

function drawing(reverse = false, parent: number[] = [], child: number[] = [], bases = false) {
  const refs = [
    [0, "INSERT", 8, "AXIS", 2, "Parent", 10, 4000, 20, 5000, 30, 450, 50, 90, ...parent],
    [0, "INSERT", 8, "OFF", 2, "Parent", 10, 9000, 20, 5000, 30, 450, 50, 90, ...parent],
  ];
  return parseDxfText([
    0, "SECTION", 2, "HEADER", 9, "$INSUNITS", 70, 4, 0, "ENDSEC",
    0, "SECTION", 2, "TABLES", 0, "TABLE", 2, "LAYER",
    0, "LAYER", 2, "AXIS", 62, 2, 0, "LAYER", 2, "OFF", 62, -3, 0, "ENDTAB", 0, "ENDSEC",
    0, "SECTION", 2, "BLOCKS",
    0, "BLOCK", 2, "Leaf", ...(bases ? [10, 100, 20, 50, 30, 10] : []),
    0, "LINE", 8, "0", 10, 0, 20, 0, 11, 1000, 21, 0, 0, "ENDBLK",
    0, "BLOCK", 2, "Parent", ...(bases ? [10, 500, 20, 200, 30, 20] : []),
    0, "INSERT", 8, "0", 2, "Leaf", 10, 2000, 20, 1000, 50, 90, ...child,
    0, "ENDBLK", 0, "ENDSEC", 0, "SECTION", 2, "ENTITIES",
    ...(reverse ? refs.reverse() : refs).flat(), 0, "ENDSEC", 0, "EOF", "",
  ].join("\n"));
}

it.each([false, true])("composes two turns without mutating reused layer-0 blocks (reverse=%s)", (reverse) => {
  const doc = drawing(reverse);
  const before = JSON.stringify(doc.blocks);
  const includeLayers = doc.layers.filter((l) => l.visible && !l.frozen).map((l) => l.name);
  const axis = cadDocumentToScene(doc, { includeLayers }).curves;
  expect(axis).toHaveLength(1);
  expect(axis[0]).toMatchObject({ layer: "AXIS", points: [{ x: 3, y: 7, z: 0.45 }, { x: 2, y: 7, z: 0.45 }] });
  const off = cadDocumentToScene(doc, { includeLayers: ["OFF"] }).curves;
  expect(off[0]).toMatchObject({ layer: "OFF", points: [{ x: 8, y: 7, z: 0.45 }, { x: 7, y: 7, z: 0.45 }] });
  expect(JSON.stringify(doc.blocks)).toBe(before);
});

it("applies each base exactly once and compounds uniform scales", () => {
  const doc = drawing(false, [41, 2, 42, 2, 43, 2], [41, 3, 42, 3, 43, 3], true);
  const [a, b] = cadDocumentToScene(doc, { includeLayers: ["AXIS"] }).curves[0].points;
  for (const [p, x] of [[a, 3], [b, -3]] as const) {
    expect(p.x).toBeCloseTo(x, 10);
    expect(p.y).toBeCloseTo(8.3, 10);
    expect(p.z).toBeCloseTo(0.35, 10);
  }
});

it("expands non-uniformly scaled nested INSERTs accurately with affine composition", () => {
  const doc = drawing(false, [41, 2], []);
  const curves = cadDocumentToScene(doc, { includeLayers: ["AXIS"] }).curves;
  expect(curves).toHaveLength(1);
  expect(curves[0].points[0].y).toBeCloseTo(9, 10);
  expect(curves[0].points[1].y).toBeCloseTo(9, 10);
  expect(curves[0].points[0].x).toBeCloseTo(3, 10);
  expect(curves[0].points[1].x).toBeCloseTo(2, 10);
});

it("keeps both uniform and non-uniform nested INSERT text and curves", () => {
  const doc = parseDxfText([
    0, "SECTION", 2, "BLOCKS",
    0, "BLOCK", 2, "Label", 0, "TEXT", 8, "0", 10, 1, 20, 0, 40, 2, 50, 15, 1, "A", 0, "ENDBLK",
    0, "BLOCK", 2, "Parent",
    0, "LINE", 8, "0", 10, 0, 20, 0, 11, 1, 21, 0,
    0, "INSERT", 2, "Label", 8, "0", 41, 3, 42, 3, 50, 30, 0, "ENDBLK", 0, "ENDSEC",
    0, "SECTION", 2, "ENTITIES",
    0, "INSERT", 2, "Parent", 8, "AXIS", 41, 2, 42, 2, 50, 60,
    0, "INSERT", 2, "Parent", 8, "AXIS", 41, 2, 42, 1, 10, 10,
    0, "ENDSEC", 0, "EOF", "",
  ].join("\n"));
  expect(doc.layers.find((l) => l.name === "AXIS")?.entityCount).toBe(4);
  const scene = cadDocumentToScene(doc);
  expect(scene.curves).toHaveLength(2);
  expect(scene.curves[1].points[1].x).toBe(12);
  expect(scene.annotations).toHaveLength(2);
  expect(scene.annotations[0]).toMatchObject({
    layer: "AXIS", value: "A", height: 12, insertion: { x: expect.closeTo(0, 10), y: expect.closeTo(6, 10) },
  });
});
