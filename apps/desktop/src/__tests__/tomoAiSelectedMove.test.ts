import { expect, it } from "vitest";
import { planTomoAiLocal } from "../ai/tomoAiEngine";
import { generateRhinoAIScript } from "../components/RhinoAIPanel";

it.each([
  "移动当前选中的中间块",
  "把当前选中的中间块沿 X 轴移动 5 米",
  "请沿 Y 轴平移所选图块 1 米",
  "Move the selected block 5m along X",
  "Please move the selected glass tower by 2 m",
])("does not substitute unrelated creation for an unbound edit: %s", prompt => {
  const plan = planTomoAiLocal(prompt);
  expect(plan.commands).toEqual([]);
  expect(plan.notes.join(" ")).toContain("Move");
  expect(generateRhinoAIScript(prompt)).toEqual([]);
});

it("does not swallow unrelated preview or visibility commands",()=>{
  expect(planTomoAiLocal("设计移动餐车").commands.length).toBeGreaterThan(0);
  expect(planTomoAiLocal("放大所选").commands).toEqual(["ZoomSelected"]);
});

it.each(["Move selected block 2 ft along X", "将选中对象沿 X 轴移动 2 英寸"])("explains unsupported imperial units without scripting: %s", prompt=>{
  const plan=planTomoAiLocal(prompt);
  expect(plan.commands).toEqual([]);
  expect(plan.summary).toContain("m, mm or cm");
  expect(plan.summary).not.toContain("cannot bind");
});
