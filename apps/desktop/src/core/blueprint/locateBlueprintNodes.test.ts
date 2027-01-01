import { describe, expect, it } from "vitest";
import type { NodeInstance, NodeSpec } from "../../types/blueprint";
import { locateBlueprintNodes } from "./locateBlueprintNodes";
import { buildNodeMenuSearch } from "./nodeMenuSearch";
const spec: NodeSpec = { kind: "input.float_slider", title: "Float Slider", category: "Input", description: "A numeric parameter", is_pure: true, inputs: [], outputs: [] };
const specs = new Map([[spec.kind, spec]]);
const slider = (id: string, label: string): NodeInstance => ({ id, label, kind: spec.kind, position: [20100, 131], params: { value: { kind: "Float", value: 6 } } });
const room = slider("v6-depth", "房间径向进深（m）"), duplicate = slider("depth-2", "房间径向进深（m）"), other = slider("gallery-width", "环廊净宽概念（m）");
describe("Locate authored Blueprint instances", () => {
  it("finds the V6 Chinese label even though the insertion catalog cannot", () => {
    expect(buildNodeMenuSearch([spec]).find("房间径向进深")).toEqual([]);
    expect(locateBlueprintNodes([room, other], specs, "房间径向进深")).toEqual([room]);
    expect(locateBlueprintNodes([room, other], specs, "房间径向进深(m)")).toEqual([room]);
  });
  it("matches IDs, bilingual types, and combined terms", () => {
    const graph = [other, room];
    expect(locateBlueprintNodes(graph, specs, " V6-DEPTH ")).toEqual([room]);
    for (const query of ["input.float_slider", "float slider", "浮点滑杆"]) expect(locateBlueprintNodes(graph, specs, query)).toEqual(graph);
    expect(locateBlueprintNodes(graph, specs, "房间 slider")).toEqual([room]);
  });
  it("preserves duplicate labels and resolves the current same-ID instance", () => {
    const graph = [other, duplicate, room], before = JSON.stringify(graph);
    expect(locateBlueprintNodes(graph, specs, "房间径向进深")).toEqual([duplicate, room]);
    const replacement = slider(room.id, "新项目房间");
    expect(locateBlueprintNodes([replacement], specs, "房间径向进深")).toEqual([]);
    expect(locateBlueprintNodes([replacement], specs, "v6-depth")[0]).toBe(replacement);
    expect(JSON.stringify(graph)).toEqual(before);
  });
  it("returns only existing nodes and keeps blank search lightweight", () => {
    expect(locateBlueprintNodes([room], specs, " ")).toEqual([]);
    expect(locateBlueprintNodes([room], specs, "sphere")).toEqual([]);
    expect(locateBlueprintNodes([room], new Map(), "房间径向进深")).toEqual([room]);
  });
});
