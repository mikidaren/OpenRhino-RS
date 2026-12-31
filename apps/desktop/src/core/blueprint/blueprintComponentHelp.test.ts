import { describe, expect, it } from "vitest";
import { buildCatalog } from "./catalog";
import { blueprintNodeHelp, blueprintPinHelp, blueprintPinLabel } from "./blueprintComponentHelp";
import { readableTitleForKind, getReadableNodeTitle } from "./blueprintReadability";
import { pinsCompatibleForWire } from "../../components/BlueprintCanvas";

describe("localized Blueprint component usage", () => {
  const catalog = buildCatalog();
  const spec = (kind: string) => catalog.find(node => node.kind === kind)!;

  it("labels and explains every shipped component in Chinese without dropping its English name", () => {
    for (const node of catalog) {
      const chinese = blueprintNodeHelp(node, "zh-CN");
      const english = blueprintNodeHelp(node, "en");
      expect(readableTitleForKind(node.kind, "zh-CN", node), node.kind).toMatch(/\p{Script=Han}/u);
      expect(chinese.title, node.kind).toContain(english.title);
      expect(chinese.rows.find(row => row.label === "定义")?.value, node.kind).toMatch(/\p{Script=Han}/u);
      expect(chinese.steps.length, node.kind).toBeGreaterThan(0);
      expect(chinese.steps.every(step => /\p{Script=Han}/u.test(step)), node.kind).toBe(true);
    }
  });

  it("tells the user how to connect a line and preserves imported or user labels", () => {
    const line = spec("curve.line");
    expect(blueprintNodeHelp(line, "zh-CN")).toMatchObject({
      title: "两点线 | Line (2-Point)",
      rows: expect.arrayContaining([{ label: "输入", value: "起点 · 三维点或向量 / 终点 · 三维点或向量" }]),
      steps: ["连接起点与终点。", "将曲线输出接到下游。"],
    });
    expect(getReadableNodeTitle({ kind: "curve.line", label: "Grid A–F" }, line, "zh-CN")).toBe("Grid A–F");
    expect(blueprintPinLabel(line.inputs[0], "en")).toBe(line.inputs[0].name);
  });

  it("describes real port type, direction, connection and numeric default", () => {
    const width = spec("solid.box").inputs.find(pin => pin.id === "width")!;
    expect(blueprintPinHelp(width, "zh-CN", true, "solid.box")).toMatchObject({
      title: "宽度 · 输入",
      rows: [{ label: "类型", value: "数值" }, { label: "单位", value: "米（m）" },
        { label: "连接", value: "已连接" }, { label: "预设值", value: "2" }],
    });
    expect(blueprintPinHelp(spec("curve.line").outputs[0], "en", false).title).toMatch(/Curve.*Output/);
  });

  it("keeps dedicated physics wires compatible with one another but not with untyped geometry", () => {
    const anchor = spec("physics.anchor");
    const solver = spec("physics.solve");
    const source = { pinType: anchor.outputs[0].pin_type, pinId: "goals", nodeKind: anchor.kind };
    const target = { pinType: solver.inputs[1].pin_type, pinId: "goals", nodeKind: solver.kind };
    expect(pinsCompatibleForWire(source, target)).toBe(true);
    expect(pinsCompatibleForWire(source, { pinType: "Geometry", pinId: "geometry" })).toBe(false);
    expect(blueprintNodeHelp(solver, "zh-CN").steps).toContain("检查求解状态与残差。");
  });
});
