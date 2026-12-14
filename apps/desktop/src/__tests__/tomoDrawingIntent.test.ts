import { expect, it, vi } from "vitest";
import { defaultTomoAiConfig, generateTomoAiPlan, planTomoAiLocal } from "../ai/tomoAiEngine";
import { generateRhinoAIScript } from "../components/RhinoAIPanel";

it.each([
  "根据这份平剖建模",
  "根据这份平剖建模，平面尺寸6000mm×4000mm，层高3300mm，板厚150mm，建墙、柱、板和1个高2100mm的门洞。",
  "按图建模", "CAD图翻模", "施工图还模", "从图纸还原这个办公楼", "用平立剖建立三维模型", "将这个 PDF 转成 3D",
  "按 DWG 建一个扭转塔", "根据导入的 DXF 生成墙柱板", "平面图和剖面图转模型",
  "Reconstruct the tower from these construction drawings",
  "Use the floor plan and section to build a model", "Convert the DWG into a 3D model",
])("stops before local templates, legacy scripts and provider approval: %s",async prompt=>{
  const approve=vi.fn(()=>false);
  const plan=planTomoAiLocal(prompt);
  expect(plan.commands).toEqual([]);
  expect(plan.notes.join(" ")).toMatch(/units|单位/);
  expect(generateRhinoAIScript(prompt)).toEqual([]);
  expect(await generateTomoAiPlan(prompt,defaultTomoAiConfig("magpie"),[],undefined,approve)).toEqual(plan);
  expect(approve).not.toHaveBeenCalled();
});

it.each(["画一个体块","画一个6层扭转塔","从模型生成施工图","把建好的模型导出为 DWG",
  "Make2D from model to PDF","Export the model as a PDF floor plan","Generate floor plans from this model",
  "将选中图块沿 Z 轴移动 450 mm","ExtrudeCrv Height=3300mm"])("leaves unrelated intent alone: %s",prompt=>{
  expect(planTomoAiLocal(prompt).needsDrawingInput).toBeUndefined();
});
