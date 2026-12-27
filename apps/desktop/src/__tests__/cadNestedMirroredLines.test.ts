import { expect, it } from "vitest";
import { CAD_INSERT_BUDGET_ERROR, cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { importArrival } from "../cad/importArrival";
import { planLastSelection } from "../app/globalSelection";

type Rows = (number | string)[];
function scene({ parent = [41, -1], child = [], extra = [], addCopies = false, rotated = false }: {
  parent?: Rows; child?: Rows; extra?: Rows; addCopies?: boolean; rotated?: boolean;
} = {}) {
  return parseDxfText([
    0, "SECTION", 2, "HEADER", 9, "$INSUNITS", 70, 6, 0, "ENDSEC",
    0, "SECTION", 2, "TABLES", 0, "TABLE", 2, "LAYER",
    0, "LAYER", 2, "PLAN", 62, 3, 0, "LAYER", 2, "DETAIL", 62, 2, 0, "ENDTAB", 0, "ENDSEC",
    0, "SECTION", 2, "BLOCKS", 0, "BLOCK", 2, "PIN", 0, "LINE", 8, "0", 10, 0, 20, 0, 11, 1, 21, 0, 0, "ENDBLK",
    0, "BLOCK", 2, "FRAME", 10, 1, 20, 1, 30, 2,
    0, "LINE", 8, "0", 10, 2, 20, 1, 30, 2, 11, 3, 21, 1, 31, 2,
    0, "LINE", 8, "DETAIL", 10, 2, 20, 2, 30, 2, 11, 3, 21, 2, 31, 2, ...extra, 0, "ENDBLK",
    0, "BLOCK", 2, "DOOR", 10, 2, 20, 3, 30, 1,
    0, "LINE", 8, "0", 10, 2, 20, 3, 30, 1, 11, 3, 21, 3, 31, 1,
    0, "INSERT", 8, "0", 2, "FRAME", 10, 6, 20, 4, 30, 2, ...child, 0, "ENDBLK", 0, "ENDSEC",
    0, "SECTION", 2, "ENTITIES",
    0, "INSERT", 8, "PLAN", 2, "DOOR", 10, 10, 20, 20, 30, 4, ...parent, ...(rotated ? [50, 90] : []),
    ...(addCopies ? [0, "INSERT", 8, "PLAN", 2, "DOOR", 10, 30, 20, 20, 30, 4,
      0, "INSERT", 8, "PLAN", 2, "DOOR", 10, 50, 20, 20, 30, 4, 41, 2] : []),
    0, "ENDSEC", 0, "EOF", "",
  ].join("\n"));
}
const warnings = (doc: ReturnType<typeof scene>) => doc.warnings.join("\n");
const tally = (doc: ReturnType<typeof scene>) => doc.layers.map((l) => [l.name, l.entityCount]);
const xyz = (rows: ReturnType<typeof cadDocumentToScene>["curves"]) =>
  rows.map((c) => c.points.map((p) => [p.x, p.y, p.z]));

it("keeps direct and nested line spans, exact inherited layers, and the SelLast receipt", () => {
  const doc = scene(), before = JSON.stringify(doc.blocks), batch = cadDocumentToScene(doc);
  expect(batch.curves.map((c) => c.layer)).toEqual(["PLAN", "PLAN", "DETAIL"]);
  expect(xyz(batch.curves)).toEqual([
    [[10, 20, 4], [9, 20, 4]], [[5, 21, 5], [4, 21, 5]], [[5, 22, 5], [4, 22, 5]],
  ]);
  expect(tally(doc)).toEqual([["PLAN", 2], ["DETAIL", 1]]);
  expect(cadDocumentToScene(doc, { includeLayers: ["DETAIL"] }).curves.map((c) => c.layer)).toEqual(["DETAIL"]);
  expect(warnings(doc)).not.toMatch(/Skipped nested INSERT/);
  expect(JSON.stringify(doc.blocks)).toBe(before);
  const arrival = importArrival(batch, []);
  const sel = planLastSelection({ selectedMeshIds: [], selectedCurveIds: [] }, false, {
    meshes: [], curves: batch.curves, hiddenMeshes: [], hiddenCurves: [], lockedMeshes: [], lockedCurves: [],
  }, arrival.selectedCurveIds, []);
  expect(sel?.patch.selectedCurveIds).toEqual(batch.curves.map((c) => c.id));
});

it("rotates reflected spans and expands all nested copies cleanly", () => {
  const doc = scene({ addCopies: true, rotated: true }), batch = cadDocumentToScene(doc);
  expect(xyz(batch.curves).slice(0, 3)).toEqual([
    [[10, 20, 4], [10, 19, 4]], [[9, 15, 5], [9, 14, 5]], [[8, 15, 5], [8, 14, 5]],
  ]);
  expect(batch.curves.map((c) => c.layer)).toEqual(["PLAN", "PLAN", "DETAIL", "PLAN", "PLAN", "DETAIL", "PLAN", "PLAN", "DETAIL"]);
  expect(tally(doc)).toEqual([["PLAN", 6], ["DETAIL", 3]]);
});

it("expands mirrored, scaled, rotated, and deeply nested INSERTs cleanly", () => {
  for (const options of [
    { parent: [41, -2] },
    { child: [50, 90] },
    { child: [41, 2] },
    { extra: [0, "ARC", 8, "0", 10, 0, 20, 0, 40, 1, 50, 0, 51, 90] },
    { extra: [0, "INSERT", 8, "0", 2, "PIN", 10, 0, 20, 0] },
  ]) {
    const doc = scene(options);
    const batch = cadDocumentToScene(doc);
    expect(batch.curves.length).toBeGreaterThanOrEqual(3);
  }
});

it("charges every newly reachable line against the existing expansion budget", () => {
  const doc = scene();
  expect(() => cadDocumentToScene(doc, {}, 4)).toThrow(CAD_INSERT_BUDGET_ERROR);
  expect(cadDocumentToScene(doc, {}, 5).curves).toHaveLength(3);
});
