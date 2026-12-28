import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";

const POWER = "78fed580-851b-46fe-af2f-6519a9d378e0";
const float = (value: number): PinValue => ({ kind: "Float", value });
const int = (value: number): PinValue => ({ kind: "Int", value });
const node = (id: string, kind: string, params: NodeInstance["params"] = {}, label?: string): NodeInstance =>
  ({ id, kind, position: [90, 80], params, label });
const wire = (from: string, source: string, to: string, target: string): Wire =>
  ({ id: `${from}/${source}/${to}/${target}`, from_node: from, from_pin: source, to_node: to, to_pin: target });
const graph = (nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph =>
  ({ version: "1", name: "Stock Power precision", description: "", nodes, wires });
const find = (g: BlueprintGraph, kind: string) => g.nodes.find(n => n.kind === kind)!;

describe("GHX stock Power", () => {
  it("reopens both authored scalars using real A/Base, B/Exponent, and Result sockets", () => {
    const input = graph([node("pow", "math.pow", { base: int(9), exp: float(-0.625) }, "+")]);
    const { xml } = exportBlueprintToGhx(input);
    expect(xml).toContain(POWER);
    expect(xml).toMatch(/param_input" index="0"[^]*?>A<\/item><item name="NickName"[^>]*>Base<\/item>[^]*?param_input" index="1"[^]*?>B<\/item><item name="NickName"[^>]*>Exponent<\/item>/);
    expect(xml).toMatch(/param_output" index="0"[^]*?>Result<\/item>[^]*?>R<\/item>/);
    expect(xml).toContain('name="number" type_name="gh_double" type_code="6">-0.625</item>');
    expect(find(parseGhxString(xml).graph, "math.pow").params).toEqual({ base: float(9), exp: float(-0.625) });
    expect(input.nodes[0].params.base).toEqual(int(9));
  });

  it.each([
    ["base", { base: float(-0), exp: float(0.5) }, 9],
    ["exp", { base: float(9), exp: float(2) }, 0.5],
  ] as const)("keeps the sole live %s socket and authored inactive fallback", (pin, params, value) => {
    const input = graph([
      node("n", "input.float_literal", { value: float(value) }),
      node("pow", "math.pow", params),
      node("body-a", "solid.box"), node("body-b", "solid.box"),
    ], [
      wire("n", "value", "pow", pin),
      wire("pow", "result", "body-a", "width"), wire("pow", "result", "body-b", "width"),
    ]);
    const { xml } = exportBlueprintToGhx(input);
    const result = xml.match(/param_output" index="0"><items count="4"><item name="InstanceGuid"[^>]*>([0-9a-f-]+)<\/item><item name="Name"[^>]*>Result<\/item>/)?.[1];
    expect(result).toBeDefined();
    expect(xml.match(new RegExp(`<item name="Source"(?: index="\\d+")?[^>]*>${result}</item>`, "g"))).toHaveLength(2);
    const opened = parseGhxString(xml).graph;
    const power = find(opened, "math.pow"), source = find(opened, "input.float_literal");
    expect(power.params).toEqual(params);
    expect(source.params.value).toEqual(float(value));
    expect(opened.wires.filter(w => w.to_node === power.id))
      .toEqual([expect.objectContaining({ from_node: source.id, from_pin: "value", to_pin: pin })]);
    for (const box of opened.nodes.filter(n => n.kind === "solid.box")) {
      expect(opened.wires).toContainEqual(expect.objectContaining({
        from_node: power.id, from_pin: "result", to_node: box.id, to_pin: "width",
      }));
    }
  });

  it("writes both native defaults as Float values on unwired stock sockets", () => {
    const { xml } = exportBlueprintToGhx(graph([node("pow", "math.pow")]));
    expect(xml.match(/name="number" type_name="gh_double" type_code="6">2<\/item>/g)).toHaveLength(2);
    expect(find(parseGhxString(xml).graph, "math.pow").kind).toBe("math.pow");
  });
});
