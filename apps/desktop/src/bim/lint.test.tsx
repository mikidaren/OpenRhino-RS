import { it, expect } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { readLabels } from "./ifc";
import { lint } from "./lint";
import { distinct, ids } from "./sources";
import type { Item } from "./index";
import { LintPanel } from "./LintPanel";
import type { KernelRenderCacheV2 } from "../app/kernelReadProjectionV2";
const guid = (n: number) => String(n).padStart(22, "0");
const sample = `#1=IFCWALL('${guid(1)}',$,'A',$,$,#11,#12,$,$);
#2=IFCOPENINGELEMENT('${guid(2)}',$,'Void',$,$,#13,#14,$,$);
#3=IFCDOOR('${guid(3)}',$,'Door',$,$,#15,#16,$,$);
#4=IFCRELVOIDSELEMENT('${guid(4)}',$,$,$,#1,#2);
#5=IFCRELFILLSELEMENT('${guid(5)}',$,$,$,#2,#3);`;
const item = (n: number, category: Item["category"]) => ({
  id: guid(n),
  name: "A" + n,
  objectId: guid(n),
  category,
  floor: { key: "1", name: "1" },
  semantic: readLabels(sample).get(guid(n)),
  search: "",
  locked: false,
});
function block(
  n: number,
  category: Item["category"],
  xyz: number[],
  size: number[],
): Item {
  const [x, y, z] = xyz,
    [a, b, c] = size;
  const cache = {
    bodyId: "b" + n,
    positions: [
      [0, 0, 0],
      [a, 0, 0],
      [0, b, 0],
      [0, 0, c],
    ],
    indices: [1, 2, 3, 0, 1, 2, 0, 3, 1, 0, 2, 3],
    placement: {
      origin: { x, y, z },
      x_axis: { x: 1, y: 0, z: 0 },
      y_axis: { x: 0, y: 1, z: 0 },
      normal: { x: 0, y: 0, z: 1 },
    },
  } as unknown as KernelRenderCacheV2;
  return { ...item(n, category), cache };
}
it("checks elevation as well as proximity and clears a corrected landing", () => {
  const stair = block(8, "Stair", [0, 0, 0], [2, 1, 1.5]),
    slab = block(9, "Slab", [2, 0, 1.3], [1, 1, 0.2]);
  expect(lint([stair, slab]).get("landing")).toEqual([slab]);
  expect(lint([stair, block(9, "Slab", [2, 0, 2.3], [1, 1, 0.2])]).size).toBe(
    0,
  );
  expect(lint([stair, { ...slab, category: "Stair" }]).size).toBe(0);
});
it("separates open shells, flat solids, duplicate sets and missing floors", () => {
  const a = block(8, "Wall", [0, 0, 0], [2, 1, 3]),
    b = block(9, "Wall", [0, 0, 0], [2, 1, 3]);
  const flat = block(10, "Slab", [2, 0, 0], [1, 1, 0]);
  const groups = lint([
    a,
    b,
    flat,
    {
      ...a,
      cache: { ...a.cache!, openShell: true },
      floor: { name: "?", key: "" },
    },
  ]);
  expect(groups.get("open")).toHaveLength(1);
  expect(groups.get("storey")).toHaveLength(1);
  expect(groups.get("zero")).toEqual([flat]);
  expect(groups.get("duplicate")).toEqual([a, b]);
});
it("pairs a door only with a live host and a void", () => {
  const door = item(3, "Door"),
    wall = item(1, "Wall");
  expect(lint([door, wall]).has("fill")).toBe(false);
  expect(lint([door]).get("fill")).toEqual([door]);
  expect(lint([door, wall]).get("empty")).toHaveLength(2);
});
it("disambiguates duplicate source IDs without touching quoted labels, comments or relations", () => {
  const text = sample + "/* #3=IFCDOOR('" + guid(3) + "',$) */";
  const out = distinct(text, new Set([guid(1)]));
  expect(ids(out).size).toBe(5);
  expect(ids(out).has(guid(1))).toBe(false);
  expect(readLabels(out).get(guid(3))?.host).toBe([...ids(out)][0]);
  expect(out.slice(out.indexOf("/*"))).toBe(text.slice(text.indexOf("/*")));
});
it("shows current repair counts separately from the source report", () => {
  const html = renderToStaticMarkup(
    <LintPanel
      items={[item(1, "Other")]}
      zh={false}
      reports={[{ status: "verified", count: 0, issues: [] }]}
      locate={() => {}}
      restore={() => {}}
    />,
  );
  expect(html).toContain("Live issues · 2");
  expect(html).toContain("verified");
  expect(html).toContain("Unclassified");
});
