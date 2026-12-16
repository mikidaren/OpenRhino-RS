import { afterEach, expect, it, vi } from "vitest";
import { BUILTIN_TOMO_SKILLS, changeTomoAiConfig, defaultTomoAiConfig, generateTomoAiPlan, planTomoAiLocal } from "./tomoAiEngine";
afterEach(()=>vi.unstubAllGlobals());
const id="cad-plan-elevation-section";

it("discovers the built-in Chinese/English CAD workflow as a non-executable skill",()=>{
  expect(BUILTIN_TOMO_SKILLS.find(s=>s.id===id)).toMatchObject({
    source:"builtin",category:"architecture", titleZh:"施工图建模｜平立剖校核", commands:[],
  });
});

it("provides actionable Chinese guidance rather than interpreting a default object height",()=>{
  const p=planTomoAiLocal("请用这份 DWG 施工图重建建筑");
  expect(p).toMatchObject({providerUsed:"local",skillId:id,commands:[],needsDrawingInput:true});
  const notes=p.notes.join(" ");
  for(const word of ["轴网","平面","剖面","立面","对象高度","窗台","冲突","楼层组","图块","缺失"])expect(notes).toContain(word);
});

it("does not call or request consent for an explicit workflow or evidence-gated remote-provider prompt",async()=>{
  const fetch=vi.fn(),approve=vi.fn(()=>true);
  vi.stubGlobal("fetch",fetch);
  const cfg=changeTomoAiConfig(defaultTomoAiConfig("openai"),{apiKey:"synth"});
  for(const v of ["CAD reconstruction checklist","Reconstruct the model from this PDF","平立剖校核"]){
    const p=await generateTomoAiPlan(v,cfg,[],undefined,approve);
    expect(p).toMatchObject({providerUsed:"local",skillId:id,commands:[],tokenUsage:{input:0,output:0,total:0}});
  }
  expect(fetch).not.toHaveBeenCalled();
  expect(approve).not.toHaveBeenCalled();
});

it("does not hijack export or promote read-only review into a geometry task",()=>{
  for(const v of ["Export DXF","从这张施工图提取尺寸，不要建模","Read this CAD drawing, do not build anything","Create a tower that is 90 m high"]){
    expect(planTomoAiLocal(v).skillId).not.toBe(id);
  }
});
