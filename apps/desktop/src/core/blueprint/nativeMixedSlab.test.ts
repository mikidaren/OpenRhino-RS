import { expect, it } from "vitest";
import { buildCatalog } from "./catalog";
import { blueprintNodeHelp } from "./blueprintComponentHelp";

it("explains native circular and polygonal openings and signed slab thickness in both languages", () => {
  const spec = buildCatalog().find((node) => node.kind === "nurbs.planar_trimmed")!;
  const zh = blueprintNodeHelp(spec, "zh-CN").steps.join(" ");
  const en = blueprintNodeHelp(spec, "en").steps.join(" ");
  expect(zh).toContain("闭合平面折线");
  expect(zh).toContain("多边形洞口");
  expect(zh).toContain("负厚度沿正法向");
  expect(en).toContain("closed planar line chain");
  expect(en).toContain("polygonal holes");
  expect(en).toContain("negative thickness along the positive normal");
  expect(en).toContain("open sheet");
});
