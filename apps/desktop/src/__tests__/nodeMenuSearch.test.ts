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

it.each([
  ["Merge", "transform.merge"], ["Stretch", "transform.stretch"],
  ["  TRANSFORM.MERGE ", "transform.merge"],
  ["直线", "curve.line"], ["线段", "curve.line"], ["平移", "transform.move"],
  ["偏移曲线", "curve.offset_2d_miter"], ["Offset Curve", "curve.offset_2d_miter"],
])("promotes only explicit exact results for %s", (text, kind) => {
  const { matches, exact } = index.query(text);
  expect(exact[0]).toBe(catalog.find(spec => spec.kind === kind));
  expect(matches.slice(0, exact.length)).toEqual(exact);
  expect(new Set(matches).size).toBe(matches.length);
  if (text === "Merge") {
    expect(matches.map(spec => spec.kind)).toContain("math.hydrostatics");
    expect(exact.map(spec => spec.kind)).not.toContain("math.hydrostatics");
  }
});

it("leaves empty searches and partial terms out of the exact group", () => {
  expect(index.query("  ")).toEqual({ matches: catalog, exact: [] });
  expect(index.query("hydr").exact).toEqual([]);
  expect(index.query("hydr").matches.map(spec => spec.kind)).toContain("math.hydrostatics");
  expect(index.query("平").exact.map(spec => spec.kind)).not.toContain("transform.move");
});
