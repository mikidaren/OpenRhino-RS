import { afterEach,expect,it,vi } from "vitest";
import { drawingIntent,usesLocalDrawingCandidate } from "./drawingIntent";
import { changeTomoAiConfig,defaultTomoAiConfig,generateTomoAiPlan,planTomoAiLocal } from "./tomoAiEngine";

afterEach(()=>vi.unstubAllGlobals());

it.each([
  ["Read the attached floor plan and tell me the dimensions","read"],
  ["Use this PDF to generate a tower","model"],
  ["从这张施工图提取尺寸","read"],
  ["从这张图纸提取尺寸，不要建模","read"],
  ["这张平面图的比例是多少","read"],
  ["Read this CAD drawing, do not build anything","read"],
  ["给我按照图纸建模","model"],
  ["从这张立面图测量层高","read"],
  ["Extract the dimensions from the floor plan","read"],
  ["Reconstruct the geometry based on the attached drawing","model"],
  ["请用这份 PDF 生成高层建筑","model"],
] as const)("intercepts %s before any provider or default template",(prompt,kind)=>{
  expect(drawingIntent(prompt)).toBe(kind);
  expect(planTomoAiLocal(prompt)).toMatchObject({needsDrawingInput:true,commands:[]});
});

it.each(["帮我导出 DXF","Export DXF","Export the current model to DWG","将选中对象沿Z轴移动300毫米",
  "Move the selected object by 3 m along X","出施工图","Create a tower that is 90 m high",
  "Read the table and list the dimensions","Read this text and show the units"])("does not treat %s as reading a drawing",prompt=>{
  expect(drawingIntent(prompt)).toBeNull();
});

it("does not seek approval or contact a configured provider for read or model-from-drawing intent",async()=>{
  const request=vi.fn(),approve=vi.fn(()=>true);
  vi.stubGlobal("fetch",request);
  const config=changeTomoAiConfig(defaultTomoAiConfig("openai"),{apiKey:"synthetic-only"});
  for(const prompt of ["Read the attached floor plan and tell me the dimensions","Use this PDF to generate a tower","从这张施工图提取尺寸"]){
    await expect(generateTomoAiPlan(prompt,config,[],"ignored-scene",approve))
      .resolves.toMatchObject({providerUsed:"local",needsDrawingInput:true,commands:[]});
  }
  expect(request).not.toHaveBeenCalled();
  expect(approve).not.toHaveBeenCalled();
});

it("does not replace an explicitly different drawing or building request with the selected DXF",()=>{
  expect(usesLocalDrawingCandidate("给我按照图纸建模")).toBe(true);
  expect(usesLocalDrawingCandidate("Model from the selected DXF contour")).toBe(true);
  for(const prompt of ["Use this PDF to generate a tower","Read the attached floor plan and tell me the dimensions",
    "根据附件A.dwg建模","按照图纸建模，生成三层办公楼","Reconstruct the model from this PDF"]){
    expect(drawingIntent(prompt)).not.toBeNull();
    expect(usesLocalDrawingCandidate(prompt)).toBe(false);
  }
});
