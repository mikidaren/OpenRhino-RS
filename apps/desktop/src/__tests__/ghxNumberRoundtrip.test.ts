import { describe, expect, it } from "vitest";
import type { BlueprintGraph, NodeInstance, Wire } from "../types/blueprint";
import { exportBlueprintToGhx, ghxCurveNotice } from "../core/blueprint/ghExport";
import { parseGhBytesSync, parseGhxString } from "../core/blueprint/ghImport";
import stock from "../core/blueprint/fixtures/stock-number-parameter.gh.json";

const node = (id: string, kind: string, params: NodeInstance["params"] = {}): NodeInstance => ({
  id, kind, position: [20, 40], params,
});
const wire = (from: string, port: string, to: string, pin: string): Wire =>
  ({ id: `${from}/${port}→${to}/${pin}`, from_node: from, from_pin: port, to_node: to, to_pin: pin });
const graph = (nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph =>
  ({ version: "1", name: "Typed Number round trip", description: "", nodes, wires });
const roundTrip = (source: BlueprintGraph) => parseGhxString(exportBlueprintToGhx(source).xml);
const float = (value: number) => ({ kind: "Float" as const, value });
const list = (value: number[]) => ({ kind: "FloatList" as const, value });

describe("GHX stock Number parameter export", () => {
  it("keeps an editable Number and both of its scalar consumers, without making a slider", () => {
    const r = roundTrip(graph([
      node("number", "input.float_literal", { value: float(4.625) }),
      node("sphere", "solid.sphere", { radius: float(1.5) }),
      node("box", "solid.box", { width: float(1.25) }),
    ], [wire("number", "value", "sphere", "radius"), wire("number", "value", "box", "width")]));
    const number = r.graph.nodes.find(n => n.kind === "input.float_literal");
    const sphere = r.graph.nodes.find(n => n.kind === "solid.sphere");
    const box = r.graph.nodes.find(n => n.kind === "solid.box");
    expect(number?.params.value).toEqual(float(4.625));
    expect(number?.params.min).toBeUndefined();
    expect(sphere?.params.radius).toEqual(float(1.5));
    expect(box?.params.width).toEqual(float(1.25));
    expect(r.graph.wires).toEqual(expect.arrayContaining([
      expect.objectContaining({ from_node: number?.id, from_pin: "value", to_node: sphere?.id, to_pin: "radius" }),
      expect.objectContaining({ from_node: number?.id, from_pin: "value", to_node: box?.id, to_pin: "width" }),
    ]));
    expect(r.warnings).toEqual([]);
  });

  it.each([[], [-4.625], [-4.625, -0, -4.625, 1e-12, 1e105]].map(values => ({ values })))(
    "keeps an ordered authored list $values and its stock List Length wiring", ({ values }) => {
      const source = graph([
        node("length", "list.length"), node("list", "input.float_list", { values: list(values) }), node("box", "solid.box"),
      ], [wire("list", "values", "length", "values"), wire("length", "count", "box", "height")]);
      const r = roundTrip(source);
      const numbers = r.graph.nodes.find(n => n.kind === "input.float_list");
      const length = r.graph.nodes.find(n => n.kind === "list.length");
      expect(numbers?.params.values).toEqual(list(values));
      expect(r.graph.wires).toContainEqual(expect.objectContaining({
        from_node: numbers?.id, from_pin: "values", to_node: length?.id, to_pin: "values",
      }));
      expect(r.warnings).toEqual([]);
    },
  );

  it("exports current live edits on the original branch of a native GH_IO binary input", () => {
    const { graph: imported } = parseGhBytesSync(Uint8Array.from(atob(stock.base64), c => c.charCodeAt(0)));
    const empty = imported.nodes.find(n => n.kind === "input.float_list" &&
      n.params.gh_number_persistent?.kind === "String" && n.params.gh_number_persistent.value.includes("{3}"));
    expect(empty).toBeDefined();
    if (!empty) return;
    const values = [11, 11, -2, 5, 1e-9, 1e100];
    const edited = { ...empty, params: { ...empty.params, values: list(values) } };
    const r = roundTrip(graph([edited]));
    const reopened = r.graph.nodes.find(n => n.kind === "input.float_list");
    expect(reopened?.params.values).toEqual(list(values));
    expect(reopened?.params.gh_number_persistent).toMatchObject({ kind: "String", value: expect.stringContaining("{3}") });
    expect(empty.params.values).toEqual(list([]));
  });

  it("preserves an unwired singleton as raw Number data rather than guessing its scalar/list role", () => {
    const r = roundTrip(graph([node("list", "input.float_list", { values: list([7.125]) })]));
    const raw = r.graph.nodes.find(n => n.kind === "gh.unmapped");
    expect(raw?.params.gh_number_persistent).toMatchObject({ kind: "String", value: expect.stringContaining("7.125") });
    expect(r.graph.nodes.some(n => n.kind === "input.float_literal" || n.kind === "input.float_list")).toBe(false);
  });

  it("warns that GHX is not a complete or externally verified backup", () => {
    const notice = ghxCurveNotice(graph([node("number", "input.float_literal")]), false);
    expect(notice).toContain("may reopen as raw data");
    expect(notice).toContain("Integer literals do not round-trip");
    expect(notice).toContain("Rhino/Grasshopper compatibility has not been verified");
    expect(notice).toContain(".orbp");
  });
});
