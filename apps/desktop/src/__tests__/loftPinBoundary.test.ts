import { expect, it } from "vitest";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import type { BlueprintGraph, NodeInstance } from "../types/blueprint";

function run(target: "a" | "c" | "curves", one = false) {
  const node = (id: string, kind: string, params: NodeInstance["params"] = {}): NodeInstance =>
    ({ id, kind, params, position: [0, 0] });
  const g: BlueprintGraph = {
    version: "1.0", name: "Loft sections", description: "",
    nodes: [
      node("bottom", "curve.rectangle"),
      node("top", "curve.rectangle", { center: { kind: "Vec3", value: { x: 0, y: 0, z: 5 } } }),
      node("collect", "list.collect_curves"),
      node("wall", target === "curves" ? "list.loft_curve_list" : "solid.loft_sections"),
      node("vp", "output.viewport", { name: { kind: "String", value: "Result" } }),
      node("begin", "event.on_build"),
    ],
    wires: [
      ["bottom", "curve", "collect", "c0"],
      ...(!one ? [["top", "curve", "collect", "c1"]] : []),
      ...(target === "c" ? [["bottom", "curve", "wall", "a"]] : []),
      ...(target !== "curves" ? [["top", "curve", "wall", "b"]] : []),
      ["collect", "curves", "wall", target],
      ["wall", "geometry", "vp", "geometry"],
      ["begin", "exec", "vp", "exec"],
    ].map(([from_node, from_pin, to_node, to_pin]) =>
      ({ id: to_node + "-" + to_pin, from_node, from_pin, to_node, to_pin })),
  };
  return evaluateGraphLocal(g);
}

it.each(["a", "c"] as const)("never silently takes the first item on Loft %s", pin => {
  const out = run(pin);
  expect(out.meshes.some(m => m.name === "Result" && m.positions.length)).toBe(false);
  expect(out.diagnostics[0].message).toContain(`Wire wall-${pin}: collect.curves → wall.${pin}`);
  expect(out.diagnostics[0].message).toContain("list.loft_curve_list");
});

it("lofts the complete list and diagnoses a lone section", () => {
  expect(run("curves").meshes.some(m => m.name === "Result" && m.indices.length)).toBe(true);
  expect(run("curves", true).diagnostics[0].message).toContain("at least two");
});
