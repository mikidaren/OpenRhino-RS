import { expect, it } from "vitest";
import { reviewLines, reviewSources } from "../ai/reviewReading";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { measureOutline, measureCourtyard } from "../ai/selectedOutline";

it("preserves the opening assumption and both operands", () => {
  const lines = reviewLines({ outer: 120, hole: 9, net: 111, z: -1.25 }, true);
  expect(lines.slice(1)).toEqual(["扣后面积 111 m² · Z -1.25 m", "外圈 120 m² − 内圈 9 m²",
    "按当前折线边界计算。若导入时弧线已转为折线，结果仅近似原图。", "仅将所选内圈视作洞口，非建筑面积。"]);
});

it("keeps world extents and area caveat", () => {
  const lines = reviewLines({ area: 12, perimeter: 14, z: 0, spanX: 4, spanY: 3 }, false);
  expect(lines.slice(1)).toEqual(["12 m² · Z 0 m", "Perimeter 14 m", "World spans X 4 m · Y 3 m",
    "Measured on current polylines. If imported arcs were sampled, results only approximate the original.", "No holes deducted. Not gross floor area."]);
});

it("distinguishes aggregate span from height", () => {
  const lines = reviewLines({ bottom: -2, top: 10, height: 12, count: 3 }, false);
  expect(lines[0]).toContain("(3)");
  expect(lines[1]).toBe("Bottom Z -2 m · Top Z 10 m · Z span 12 m");
  expect(lines[2]).toContain("No grade or FAR inferred.");
});

it("distinguishes same-name replacements and restored selections without leaking geometry", () => {
  const source = (id: string) => ({ id, name: "Roof\nA", layer: "L2", positions: [[88,99,77]] });
  const lines = ["A", "B", "A"].map(id => reviewSources([source(id)], false)[0]);
  expect(lines).toEqual(["A", "B", "A"].map(id => "Source · Roof A · Layer L2 · ID " + id));
  expect(reviewSources([{}, {}], true, true)).toEqual(["外圈 · ID 未提供", "内圈 · ID 未提供"]);
});

it("labels sampled DXF arcs as model polyline readings in both outline and opening copies", () => {
  // Two semicircles, radius 50 m. Default CAD import retains 64 chords, not the arcs.
  const doc = parseDxfText([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"LWPOLYLINE",8,"COURT",90,2,70,1,38,450,
    10,-50000,20,0,42,1,10,50000,20,0,42,1,0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  const [ring] = cadDocumentToScene(doc).curves;
  const outer = measureOutline(ring)!;
  expect(outer.area).toBeCloseTo(32 * 2500 * Math.sin(Math.PI / 32), 8);
  expect(Math.PI * 2500 - outer.area).toBeGreaterThan(12);
  const hole = { ...ring, points: ring.points.map(({ x, y, z }) => ({ x: x / 2, y: y / 2, z })) };
  const opening = measureCourtyard([ring, hole])!;
  for (const reading of [outer, opening]) {
    expect(reviewLines(reading, true).join("\n")).toContain("按当前折线边界计算。若导入时弧线已转为折线，结果仅近似原图。");
    expect(reviewLines(reading, false).join("\n")).toContain("Measured on current polylines. If imported arcs were sampled, results only approximate the original.");
  }
});
