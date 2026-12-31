import { describe, expect, it } from "vitest";
import { COMMAND_COPY } from "../rhino/commandCopy";
import { commandSummary, localizeCommandText, commandOptionLabel } from "./commandLineLocale";
import { findCommandSpec, loadRhinoCommandCopy, RHINO_COMMAND_CATALOG } from "../rhino/commands";
import { startInteractiveSession } from "../rhino/interactive";

describe("command line locale presentation", () => {
  it("localizes actual Sweep1/Sweep2 stage and review text without changing command tokens or IDs", () => {
    const rows = [
      ["Sweep1: select rail.", "选择轨道曲线"], ["Sweep1: select one open section.", "选择一条开放截面曲线"],
      ["Sweep2: select first rail.","第一条轨道"], ["Sweep2: select second rail.","第二条轨道"],
      ["Sweep1: one section selected. Enter to review the native sweep; Esc cancels.","已选择一条截面"],
      ["Review the native swept surface and arrows: rail r1 → section s. Open section: no seam. Native default only; no rail/section flips or alternative fitting modes. Confirm or Esc.","轨道 r1 → 截面 s"],
      ["Sweep1: only the shown native default is supported. Select Confirm to create or Esc to cancel.","选择 Confirm"],
      ["Sweep1: published one exact sweep.","已生成一个精确扫掠"],
      ["Sweep1: multiple sections are not supported. No geometry changed.", "不支持多个截面"],
    ];
    for (const [raw, expected] of rows) {
      expect(localizeCommandText("zh-CN",raw)).toContain(expected);
      expect(localizeCommandText("en",raw)).toBe(raw);
    }
    expect(commandOptionLabel("zh-CN","Confirm")).toBe("确认 Confirm");
    expect(commandOptionLabel("en","Confirm")).toBe("Confirm");
  });
  it("localizes the current ordinary Block base prompt and actual name diagnostics",()=>{
    const session=startInteractiveSession("Block",{},["target-id"]);
    expect(session.prompt).toBe("Pick the block insertion base point (optional Name=):");
    expect(localizeCommandText("zh-CN",session.prompt)).toBe("指定块插入基准点（可选 Name=）：");
    expect(localizeCommandText("en",session.prompt)).toBe(session.prompt);
    for(const [raw,zh] of [
      ["Block: use a nonempty name of at most 128 characters.","非空名称"],
      ["Block: that name is already in use. Enter a different Name=.","其他 Name="],
      ["Block: enter a valid Name= before picking the base point.","有效的 Name="],
    ]){expect(localizeCommandText("zh-CN",raw)).toContain(zh);expect(localizeCommandText("en",raw)).toBe(raw);}
  });
  it("localizes real point-acquisition sessions rather than changing execution data",()=>{
    const expected: Record<string,string>={Line:"直线起点",Polyline:"多重直线起点",Rectangle:"矩形",Box:"底面",Circle:"圆心",Move:"移动基准点",Rotate:"旋转中心",Scale1D:"单轴缩放",Mirror:"镜像平面",ArrayPolar:"环形阵列",Dim:"标注点",Distance:"测距起点"};
    for(const [name,word] of Object.entries(expected)){
      const session=startInteractiveSession(name,{},["target-id"]);
      expect(localizeCommandText("zh-CN",session.prompt),name).toContain(word);
      expect(localizeCommandText("en",session.prompt)).toBe(session.prompt);
      expect(session.commandName).toBe(name);
    }
  });
  it("uses translated actual option-help grammar, never changes raw/user diagnostics",()=>{
    expect(localizeCommandText("zh-CN","Torus options - Radius/MajorRadius or press Enter/Space (select a mesh)")).toBe("Torus 选项：输入 Radius/MajorRadius，或按 Enter/Space 确认（选择一个网格）。");
    const raw='Cannot open file "D:/Models/Start point.dxf" (EACCES)';
    expect(localizeCommandText("zh-CN",raw)).toBe(raw);
    expect(localizeCommandText("zh-CN",'Unknown command “mispell”. Did you mean: Move, Mirror?')).toBe('未知命令“mispell”。是否要使用：Move, Mirror？');
    expect(localizeCommandText("zh-CN","Sweep1: 未选择轨道。")).toBe("Sweep1: 未选择轨道。");
    expect(commandSummary("zh-CN",findCommandSpec("Sweep1")!)).toMatch(/扫掠/);
    expect(commandSummary("zh-CN",{name:"FixtureCold",summary:"",prompt:"FixtureCold — enter options."})).toBe("");
  });
  it("audits the full authored command-copy catalog without pretending untranslated rows passed",()=>{
    const prompts = COMMAND_COPY.map(([name,_,prompt])=>({name,prompt,zh:localizeCommandText("zh-CN",prompt)}));
    const localized=prompts.filter(row=>/[\u3400-\u9fff]/u.test(row.zh));
    const summaryCount=COMMAND_COPY.filter(([name,summary,prompt])=>/[\u3400-\u9fff]/u.test(commandSummary("zh-CN",{name,summary,prompt}))).length;
    console.log(`Command catalog: ${localized.length}/${prompts.length} localized prompts, ${summaryCount}/${prompts.length} Chinese summaries; ${prompts.length-localized.length} prompts remain English.`);

    expect(localized.length).toBe(prompts.length);
    expect(summaryCount).toBe(prompts.length);
    for(const row of prompts)expect(localizeCommandText("en",row.prompt)).toBe(row.prompt);
  });
  it("audits ordinary and exact command registry overrides",async()=>{
    await loadRhinoCommandCopy();
    const unmatched=new Map<string,string>();
    for(const spec of RHINO_COMMAND_CATALOG) for(const s of [spec,findCommandSpec(spec.name,undefined,{authority:"exactV2"})!]) if(s && !/[\u3400-\u9fff]/u.test(localizeCommandText("zh-CN",s.prompt)))unmatched.set(s.name+" | "+s.prompt,s.prompt);
    expect([...unmatched.keys()]).toEqual([]);
  });
});