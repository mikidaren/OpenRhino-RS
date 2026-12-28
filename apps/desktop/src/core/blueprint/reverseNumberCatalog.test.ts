import { expect, it } from "vitest";
import { buildCatalog } from "./catalog";

it("declares Reverse Number List as a distinct pure numeric list operation", () => {
  const catalog = buildCatalog();
  const reverse = catalog.filter(node => node.kind === "list.reverse_float");
  expect(reverse).toHaveLength(1);
  expect(reverse[0]).toMatchObject({
    title: "Reverse Number List", is_pure: true,
    inputs: [{id: "values", pin_type: "FloatList", default_value: {kind: "FloatList", value: []}}],
    outputs: [{id: "values", pin_type: "FloatList", default_value: {kind: "FloatList", value: []}}],
  });
  expect(catalog.find(node => node.kind === "list.sub_list")?.inputs.some(pin => pin.id === "points" && pin.pin_type === "Vec3List")).toBe(true);
});
