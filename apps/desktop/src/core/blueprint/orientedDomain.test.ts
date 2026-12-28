import { describe, expect, it } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../projectIO";
import type { BlueprintGraph, PinValue } from "../../types/blueprint";
import { buildCatalog } from "./catalog";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";

describe("oriented Domain pin contracts", () => {
  it("exposes typed Construct/Deconstruct Domain and Steps distinct from legacy Number Range count", () => {
    const specs = new Map(buildCatalog().map(spec => [spec.kind, spec]));
    const build = specs.get("math.construct_domain");
    const split = specs.get("math.deconstruct_domain");
    const range = specs.get("list.domain_range");
    expect(build?.inputs.map(p => [p.id, p.pin_type])).toEqual([["start", "Float"], ["end", "Float"]]);
    expect(build?.outputs.map(p => [p.id, p.pin_type])).toEqual([["domain", "Interval"]]);
    expect(split?.inputs.map(p => [p.id, p.pin_type, p.default_value])).toEqual([["domain", "Interval", null]]);
    expect(split?.outputs.map(p => [p.id, p.pin_type])).toEqual([["start", "Float"], ["end", "Float"]]);
    expect(range?.inputs.map(p => [p.id, p.pin_type, p.default_value])).toEqual([
      ["domain", "Interval", { kind: "Interval", value: { start: 0, end: 1 } }],
      ["steps", "Int", { kind: "Int", value: 10 }],
    ]);
    expect(range?.outputs.map(p => [p.id, p.pin_type])).toEqual([["values", "FloatList"]]);
    expect(specs.get("list.range")?.inputs.map(p => p.id)).toEqual(["start", "end", "count", "count_is_steps"]);
  });

  it.each([[3, 1], [2.25, 2.25]])("round-trips the original oriented %s → %s in both graph files", (start, end) => {
    const domain: PinValue = { kind: "Interval", value: { start, end } };
    const graph: BlueprintGraph = {
      version: "1", name: "Oriented Domain", description: "", wires: [],
      nodes: [{ id: "range", kind: "list.domain_range", position: [0, 0], params: { domain } }],
    };
    for (const encoded of [serializeStandaloneBlueprint(graph, []), serializeTomo3DProjectStrict({ blueprint: graph })]) {
      const result = deserializeTomo3DProject(encoded);
      expect(result.ok && result.project.blueprint?.nodes[0]?.params.domain).toEqual(domain);
    }
  });
});
