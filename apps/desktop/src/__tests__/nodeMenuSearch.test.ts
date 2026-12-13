import { expect, it } from "vitest";
import { buildCatalog } from "../core/blueprint/catalog";
import { buildNodeMenuSearch } from "../core/blueprint/nodeMenuSearch";

const catalog = buildCatalog();
const index = buildNodeMenuSearch(catalog);

it.each([
  ["矩形", "curve.rectangle"], [" 挤出 ", "solid.extrude"],
  ["放样", "solid.loft_sections"], ["移动", "transform.move"],
  ["偏移曲线", "curve.offset_2d_miter"], ["Offset Curve", "curve.offset_2d_miter"],
])("finds %s without changing the underlying spec", (q, kind) => {
  expect(index.find(q)[0]).toBe(catalog.find(s => s.kind === kind));
});

it("preserves English, IDs, empty filters and the experimental warning", () => {
  expect(index.find("   ")).toEqual(catalog);
  expect(index.find("Extrude")).toContain(catalog.find(s => s.kind === "solid.extrude"));
  expect(index.title(index.find("SOLID.LOFT_SECTIONS")[0])).toBe("放样");
  expect(index.title(index.find("curve.offset_normal")[0])).toContain("跨端");
});
