import { expect, it } from "vitest";
import type { BlueprintGraph } from "../../types/blueprint";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";

const power = "78fed580-851b-46fe-af2f-6519a9d378e0";
const panel = "59e0b89a-e487-49f8-bab8-b5bab16be14c";
const id = (n: number) => `74e975b8-cdeb-4879-80f2-${String(n).padStart(12, "0")}`;
const text = (name: string, value: string) => `<item name="${name}" type_code="10">${value}</item>`;
const guid = (name: string, value: string) => `<item name="${name}" type_code="9">${value}</item>`;
const source = (...ids: number[]) =>
  `<item name="SourceCount" type_code="3">${ids.length}</item>` +
  ids.map((n, i) => `<item name="Source" type_code="9" index="${i}">${id(n)}</item>`).join("");
const object = (cls: string, n: number, name: string, body: string) =>
  `<chunk name="Object">${guid("GUID", cls)}${text("Name", name)}<chunk name="Container">` +
  `${guid("InstanceGuid", id(n))}${text("Name", name)}${body}</chunk></chunk>`;
const port = (dir: "in" | "out", slot: number, n: number, name: string, nick: string, ...inlets: number[]) =>
  `<chunk name="param_${dir}put" index="${slot}">${guid("InstanceGuid", id(n))}` +
  `${text("Name", name)}${text("NickName", nick)}${source(...inlets)}</chunk>`;
const panelNode = (n: number, value: string, ...inlets: number[]) =>
  object(panel, n, "Panel", text("UserText", value) + source(...inlets));
const arithmetic = (cls: string, name: string, n: number, reverse = false, extraA: number[] = []) => {
  const a = port("in", 0, n + 4, "A", "A", n + 1, ...extraA), b = port("in", 1, n + 5, "B", "B", n + 2);
  const out = port("out", 0, n + 6, "Result", "R");
  return [
    panelNode(n + 1, "3.6"), panelNode(n + 2, "2"),
    object(cls, n, name, (reverse ? b + a : a + b) + out),
    panelNode(n + 3, "", n + 6),
  ].join("");
};
const operators = [
  ["a0d62394-a118-422d-abb3-6af115c75b25", "Addition", "math.add"],
  ["2c56ab33-c7cc-4129-886c-d5856b714010", "Subtraction", "math.sub"],
  ["b8963bb1-aa57-476e-a20e-ed6cf635a49c", "Multiplication", "math.mul"],
  ["9c85271f-89fa-4e9f-9f4a-d75802120ccc", "Division", "math.div"],
] as const;
const load = (body: string) => parseGhxString(`<Archive><chunk name="DefinitionObjects">${body}</chunk></Archive>`).graph;
const requireValues = (g: BlueprintGraph, kind: string, inputs: readonly string[]) => {
  const target = g.nodes.find(n => n.kind === kind)!;
  expect(g.wires.filter(w => w.to_node === target.id)).toHaveLength(inputs.length);
  for (const [i, pin] of inputs.entries()) {
    const wire = g.wires.find(w => w.to_node === target.id && w.to_pin === pin)!;
    const node = g.nodes.find(n => n.id === wire.from_node)!;
    expect(wire.from_pin).toBe("value");
    expect(node.kind).toBe("input.float_literal");
    expect(node.params.value).toEqual({ kind: "Float", value: i ? 2 : 3.6 });
  }
  expect(g.wires.some(w => w.from_node === target.id && w.from_pin === "result" && w.to_pin === "panel")).toBe(true);
};

it.each([false, true])("binds original Power A/B to typed scalars by inlet index with reversed records=%s", (reverse) => {
  let g = load(arithmetic(power, "Power", 10, reverse) +
    operators.map(([cls, name], i) => arithmetic(cls, name, 20 + i * 10)).join(""));
  for (let pass = 0; pass < 3; pass++) {
    requireValues(g, "math.pow", ["base", "exp"]);
    for (const [,, kind] of operators) requireValues(g, kind, ["a", "b"]);
    if (pass < 2) g = parseGhxString(exportBlueprintToGhx(g).xml).graph;
  }
});

it("retains merged/mixed authorship and does not promote A/B on a foreign Power-like class", () => {
  const g = load(arithmetic(power, "Power", 10, false, [30]) + panelNode(30, "4") +
    arithmetic(id(98), "Power", 50));
  const at = (n: number) => g.nodes.find(node => node.id === id(n))!;
  expect(g.wires.filter(w => w.to_node === id(10) && w.to_pin === "base")).toHaveLength(2);
  expect([11, 30, 51, 52].map(n => at(n).kind)).toEqual(Array(4).fill("gh.unmapped"));
  expect(at(12).params.value).toEqual({ kind: "Float", value: 2 });
});
