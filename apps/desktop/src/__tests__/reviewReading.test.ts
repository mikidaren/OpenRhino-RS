import { expect, it } from "vitest";
import { reviewLines, reviewSources } from "../ai/reviewReading";

it("preserves the opening assumption and both operands", () => {
  const lines = reviewLines({ outer: 120, hole: 9, net: 111, z: -1.25 }, true);
  expect(lines.slice(1)).toEqual(["扣后面积 111 m² · Z -1.25 m", "外圈 120 m² − 内圈 9 m²", "仅将所选内圈视作洞口，非建筑面积。"]);
});

it("keeps world extents and area caveat", () => {
  const lines = reviewLines({ area: 12, perimeter: 14, z: 0, spanX: 4, spanY: 3 }, false);
  expect(lines.slice(1)).toEqual(["12 m² · Z 0 m", "Perimeter 14 m", "World spans X 4 m · Y 3 m", "No holes deducted. Not gross floor area."]);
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
