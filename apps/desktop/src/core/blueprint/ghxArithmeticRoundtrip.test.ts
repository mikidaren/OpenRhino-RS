import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";

const STOCK = [
  ["math.sub", "2c56ab33-c7cc-4129-886c-d5856b714010", 0, 0],
  ["math.mul", "b8963bb1-aa57-476e-a20e-ed6cf635a49c", 1, 1],
  ["math.div", "9c85271f-89fa-4e9f-9f4a-d75802120ccc", 0, 1],
] as const;
const float = (value: number): PinValue => ({ kind: "Float", value });
const int = (value: number): PinValue => ({ kind: "Int", value });
const node = (id: string, kind: string, params: NodeInstance["params"] = {}): NodeInstance =>
  ({ id, kind, position: [80, 90], params });
const wire = (from: string, source: string, to: string, target: string): Wire =>
  ({ id: `${from}/${source}/${to}/${target}`, from_node: from, from_pin: source, to_node: to, to_pin: target });
const graph = (nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph =>
  ({ version: "1", name: "Stock arithmetic precision", description: "", nodes, wires });
const find = (g: BlueprintGraph, kind: string) => g.nodes.find(n => n.kind === kind)!;

describe("GHX fixed binary arithmetic", () => {
  it.each(STOCK)("reopens %s using two authentic generic sockets and one shared Result", (kind, guid) => {
    const input = graph([
      node("source", "input.float_slider", { value: float(7.5) }),
      node("op", kind, { a: float(-0), b: float(-2.375) }),
      node("first", "solid.box"), node("second", "solid.box"),
    ], [wire("source", "value", "op", "a"), wire("op", "result", "first", "width"), wire("op", "result", "second", "width")]);
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain(guid);
    expect(xml).toMatch(/param_input" index="0"[^]*?>A<\/item>[^]*?param_input" index="1"[^]*?>B<\/item>/);
    expect(xml).toContain('name="TypeName" type_name="gh_string" type_code="10">Grasshopper.Kernel.Types.GH_Number</item>');
    const output = xml.match(/param_output" index="0"><items count="4"><item name="InstanceGuid"[^>]*>([0-9a-f-]+)<\/item>[^]*?>Result<\/item><item name="NickName"[^>]*>R</)?.[1];
    expect(output).toBeDefined();
    expect(xml.match(new RegExp(`<item name="Source"(?: index="\\d+")?[^>]*>${output}</item>`, "g"))).toHaveLength(2);
    const opened = parseGhxString(xml).graph;
    const op = find(opened, kind), slider = find(opened, "input.float_slider");
    expect(op.params).toEqual({ a: float(-0), b: float(-2.375) });
    expect(slider.params.value).toEqual(float(7.5));
    expect(opened.wires).toContainEqual(expect.objectContaining({
      from_node: slider.id, from_pin: "value", to_node: op.id, to_pin: "a",
    }));
    for (const box of opened.nodes.filter(n => n.kind === "solid.box")) {
      expect(opened.wires).toContainEqual(expect.objectContaining({
        from_node: op.id, from_pin: "result", to_node: box.id, to_pin: "width",
      }));
    }
  });

  it.each(STOCK)("keeps %s Canvas defaults when the original graph omitted values", (kind, _guid, a, b) => {
    const { xml } = exportBlueprintToGhx(graph([node("op", kind)]));
    expect(find(parseGhxString(xml).graph, kind).params).toEqual({ a: float(a), b: float(b) });
  });

  it("keeps a live divisor on B without swapping the editable numerator into B", () => {
    const input = graph([
      node("div", "math.div", { a: int(9), b: float(2.25) }),
      node("b", "input.float_literal", { value: float(3.75) }),
    ], [wire("b", "value", "div", "b")]);
    const { xml } = exportBlueprintToGhx(input);
    const opened = parseGhxString(xml).graph;
    const op = find(opened, "math.div"), divisor = find(opened, "input.float_literal");
    expect(op.params).toEqual({ a: float(9), b: float(2.25) });
    expect(divisor.params.value).toEqual(float(3.75));
    expect(opened.wires).toContainEqual(expect.objectContaining({
      from_node: divisor.id, from_pin: "value", to_node: op.id, to_pin: "b",
    }));
  });
});
