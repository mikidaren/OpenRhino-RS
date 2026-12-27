import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { Workspace } from "./workspace";
import { AssetShelf } from "./AssetPanel";
import { defaultMount } from "./model";

it("translates both the shelf and library folders without changing stored names", () => {
  const w = new Workspace();
  w.items.set("chair", { id: "chair", file: new Blob(), favorite: false, name: "Reed · 餐椅", folder: "座椅" });
  w.message = "a.glb · Empty GLB · b.step · GLB 转换失败";
  const en = renderToStaticMarkup(<AssetShelf w={w} zh={false} />);
  expect(en).toContain("b.step · GLB conversion failed");
  expect(renderToStaticMarkup(<AssetShelf w={w} zh />)).toContain("a.glb · GLB 文件为空");
  expect(en).toContain("Reed · Dining chair");
  expect(en).toContain('value="座椅">Seating');
  expect(renderToStaticMarkup(<AssetShelf w={w} zh />)).toContain("Reed · 餐椅");
});

it("only warns when the replacement would discard a zone override", () => {
  const w = new Workspace();
  w.instances = [
    {
      key: "a",
      id: "chair",
      family: "chair",
      angle: 0,
      scale: 1,
      point: [0, 0, 0],
      plane: [0, 0, 0, 1],
      layer: "chairs",
      mount: defaultMount(),
    },
  ];
  w.instances.push({ ...w.instances[0], key: "b", zones: { 0: "steel" } });
  w.select("a");
  expect(w.losesZones(true)).toBe(false);
  w.focus = "bench";
  expect(w.losesZones(false)).toBe(false);
  expect(w.losesZones(true)).toBe(true);
  expect(w.past).toHaveLength(0);
});
