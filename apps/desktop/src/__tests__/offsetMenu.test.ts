import { it, expect } from "vitest";
import { buildCatalog } from "../core/blueprint/catalog";
import {
  getReadableNodeTitle, offsetMenuTitle, prioritizePlanarOffset, semanticSubtitle,
} from "../core/blueprint/blueprintReadability";

it("offers a planar offset first without remapping normal or NURBS nodes", () => {
  const catalog = buildCatalog();
  const before = catalog.map(s => s.kind);
  const matches = catalog.filter(s => offsetMenuTitle(s, "zh-CN").includes("偏移曲线"));
  expect(prioritizePlanarOffset(matches, "偏移曲线").map(s => s.kind)).toEqual([
    "curve.offset_2d_miter", "nurbs.offset_curve", "curve.offset_normal",
  ]);
  expect(prioritizePlanarOffset(matches, "curve.offset_normal")).toBe(matches);
  const normal = matches.find(s => s.kind === "curve.offset_normal")!;
  expect(offsetMenuTitle(normal, "zh-CN")).toContain("跨端");
  expect(semanticSubtitle(normal, normal, "en")).toContain("Web/Rust");
  expect(getReadableNodeTitle({ kind: normal.kind, label: "保留名称" }, normal, "zh-CN")).toBe("保留名称");
  expect(catalog.map(s => s.kind)).toEqual(before);
});
