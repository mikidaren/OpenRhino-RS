import {expect,it,vi} from "vitest";
import {defaultTomoAiConfig,generateTomoAiPlan,planTomoAiLocal} from "../ai/tomoAiEngine";
import {generateTomoAIScript} from "../components/TomoAIPanel";

it.each(["先别画，只说一下怎么开洞","照附件把二楼那圈墙起一下","说一下庭院日照分析怎么做，不要生成几何",
  "Unknown design request without evidence","How do I create a twisted tower?", "不要用图纸建模，只把选中的墙按现状导出成 PDF。",
  "Show all?", "根据附件建一个玻璃塔", "窗跟 A-203 对齐，把开口压到同一标高", "就照刚发的那套来，二层外沿往外挑半米",
  "Box", "日照", "商业", "楼梯", "core", "drawing", "small change", "review my tower", "设计移动餐车", "a simple house"
])("does not substitute a model or contact a provider for %s",async prompt=>{
  const approve=vi.fn(()=>false);
  const local=planTomoAiLocal(prompt);
  expect(local.commands).toEqual([]);
  expect(generateTomoAIScript(prompt)).toEqual([]);
  expect(await generateTomoAiPlan(prompt,defaultTomoAiConfig("magpie"),[],undefined,approve)).toEqual(local);
  expect(approve).not.toHaveBeenCalled();
});
it("only produces the generic block when explicitly requested",()=>{
  expect(generateTomoAIScript("Create a schematic massing")).toEqual(["Box Width=12 Depth=12 Height=3","ZoomExtents"]);
});

it("keeps a precise Box local and limits the schematic example to one box",async()=>{
  const approve=vi.fn(()=>true);
  const config=defaultTomoAiConfig("magpie");
  const request=(prompt:string)=>generateTomoAiPlan(prompt,config,[],undefined,approve);
  const fetchMock=vi.fn();
  vi.stubGlobal("fetch",fetchMock);
  try {
    expect((await request("Create a box 4.125×2.75×1.9 m")).commands).toEqual(["Box Width=4.125m Depth=2.75m Height=1.9m"]);
    expect(approve).not.toHaveBeenCalled();
    const box="Box Width=5 Depth=4 Height=3";
    for(const content of [box+"\nSphere 9",box]){
      fetchMock.mockResolvedValueOnce({ok:true,json:async()=>({choices:[{message:{content}}]})});
      const plan=await request("Create a schematic massing");
      expect(plan.commands).toEqual([content===box?box:"Box Width=12 Depth=12 Height=3","ZoomExtents"]);
    }
    expect(fetchMock).toHaveBeenCalledTimes(2);
  } finally {vi.unstubAllGlobals();}
});

it("allows an explicitly requested example, not its bare topic",()=>{
  expect(planTomoAiLocal("Demo:twisted-tower").skillId).toBe("twisted-tower");
  expect(planTomoAiLocal("Create a tower").skillId).toBe("openbim-core");
});
