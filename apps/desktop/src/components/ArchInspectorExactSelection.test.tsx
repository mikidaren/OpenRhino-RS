import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import ArchInspector, { type ArchInspectorProps } from "./ArchInspector";

const base: ArchInspectorProps = {
  selectedMeshes: [], allMeshes: [], subObject: null, archPropsMap: {}, levels: [], layers: [], units: "m",
  onUpdateArchProps: vi.fn(), onRenameMesh: vi.fn(), onResizeMesh: vi.fn(), onAssignLayer: vi.fn(),
  onSubObjectPushPull: vi.fn(), onSubObjectInset: vi.fn(), onSubObjectDelete: vi.fn(), onClearSubObject: vi.fn(),
  onRunCommand: vi.fn(),
};
const legacy: NonNullable<ArchInspectorProps["subObject"]> = {
  meshId: "mesh", kind: "face", triangleIndices: [], vertexIndices: [], normal: [0,0,1], centroid: [0,0,0], area: 1,
};
const pick = {bodyId: "solid-box", kind: "face" as const, id: "topology-7"};
function render(props: Partial<ArchInspectorProps>) {
  return renderToStaticMarkup(<ArchInspector {...base} {...props}/>);
}

describe("ArchInspector exact selection", () => {
  it.each(["face","edge"] as const)("labels a whole body picked on a %s and omits incidental topology", kind => {
    const html = render({exactV2Selection: {intent: "body", pick: {...pick, kind}}, subObject: legacy});
    expect(html).toContain("Exact v2 · Body");
    expect(html).toContain("solid-box");
    expect(html).not.toContain("topology-7");
    expect(html).not.toContain("Ctrl+Shift select");
    expect(html).not.toContain("No object selected");
    expect(html).toContain("Mass properties are not available");
  });
  it.each([["face","面"],["edge","边"]] as const)("shows the selected %s and its topology ID in Chinese", (kind, label) => {
    const html = render({language: "zh-CN", exactV2Selection: {intent: "subObject", pick: {...pick, kind}}});
    expect(html).toContain("精确内核 v2 · " + label);
    expect(html).toContain(label + " ID");
    expect(html).toContain("实体 ID");
    expect(html).toContain("topology-7");
    expect(html).toContain("当前选择暂无质量属性。");
  });
  it("accepts a whole-body pick without a topology ID", () => {
    expect(render({exactV2Selection: {intent: "body", pick: {...pick, id: ""}}})).toContain("Exact v2 · Body");
  });
  it.each([
    {intent: "body" as const, pick: {...pick, bodyId:" "}},
    {intent: "subObject" as const, pick: {...pick, id:" "}},
    {intent: "subObject" as const, pick: {...pick, bodyId:""}},
  ])("does not render an incomplete exact target or suppress a valid legacy selection", invalid => {
    expect(render({exactV2Selection: invalid})).toContain("No object selected");
    const html = render({exactV2Selection: invalid, subObject: legacy});
    expect(html).not.toContain("exact-v2-selection-card");
    expect(html).toContain("Ctrl+Shift select");
  });
  it("renders multi-selection exact v2 card with counts and IDs instead of No object selected", () => {
    const html = render({
      exactV2Selection: null,
      exactV2MultiSelection: { bodyIds: ["body_a", "body_b"], curveIds: ["curve_1"], pointIds: [] },
    });
    expect(html).toContain("exact-v2-multi-selection-card");
    expect(html).toContain("3 objects selected");
    expect(html).toContain("body_a");
    expect(html).toContain("body_b");
    expect(html).toContain("curve_1");
    expect(html).not.toContain("No object selected");
  });
});
