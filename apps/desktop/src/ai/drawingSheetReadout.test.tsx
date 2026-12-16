import { describe,expect,it,vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { isAutomaticSheetWish,loadSheetPreview } from "./drawingSheetReadout";
import type { DrawingSheetReadout,DrawingSheetReader } from "./drawingSheetReadout";
import { drawingIntent,usesLocalDrawingCandidate } from "./drawingIntent";
import { TomoAIDrawingSheetPreview } from "../components/TomoAIDrawingSheetPreview";

// Fabricated local projection only. Not interpreted DXF, not parsed source, no App authority.
const witness=(ref:string,label:string)=>({ref,label});
const complete:DrawingSheetReadout={
  regions:[
    {id:"P-1",kind:"plan",confidence:"supported",region:"左上图区",witnesses:[witness("#21","首层平面")]},
    {id:"V-1",kind:"elevation",confidence:"candidate",region:"右上图区",witnesses:[witness("#42","东立面")]},
    {id:"S-1",kind:"section",confidence:"supported",region:"左下图区",witnesses:[witness("#97","首层剖面")]},
  ],
  pairing:{kind:"supported",value:{planIds:["P-1"],verticalId:"S-1"},witnesses:[witness("#103","视图对应索引")]},
  units:{kind:"supported",value:{name:"毫米",metresPerSourceUnit:.001},witnesses:[witness("$INSUNITS","原图头单位")]},
  height:{kind:"supported",value:{verticalId:"S-1",baseMetres:0,topMetres:3.2},witnesses:[witness("#201","标高注记"),witness("#202","标高标记")]},
};
function live(result:DrawingSheetReadout|null=complete) {
  let current:object|null={};
  return {
    switchSource:()=>{current={};},
    coldOpen:()=>{current=null;},
    reader:{currentScope:()=>current,read:async()=>result} satisfies DrawingSheetReader,
  };
}
function render(lease:Awaited<ReturnType<typeof loadSheetPreview>>) {
  return renderToStaticMarkup(<TomoAIDrawingSheetPreview lease={lease} zh onAcknowledge={()=>{}} onDismiss={()=>{}}/>);
}
describe("local TOMO AI sheet preview",()=>{
  it.each(["给我按照图纸建模","请按照当前图纸进行建模。","Please build from the current drawing."])("claims only a generic current drawing wish: %s",prompt=>expect(isAutomaticSheetWish(prompt)).toBe(true));
  it.each(["按照所选DXF轮廓建模","根据别的图纸建模","用这个PDF建模","从这张施工图提取尺寸","给我按图纸建模但不要建模","导出DXF"])("does not repurpose another workflow: %s",prompt=>expect(isAutomaticSheetWish(prompt)).toBe(false));
  it("leaves the explicit old selection pilot and drawing-read guard distinguishable",()=>{
    expect(usesLocalDrawingCandidate("按照所选DXF轮廓建模")).toBe(true);
    expect(drawingIntent("从这张施工图提取尺寸")).toBe("read");
    expect(drawingIntent("导出DXF")).toBeNull();
  });
  it("displays attributed regions, units and levels; acknowledgment only marks the ephemeral preview once",async()=>{
    const {reader}=live();
    const lease=await loadSheetPreview(reader);
    const html=render(lease);
    for (const text of ["图纸识别预览（只读）","平面图","立面图","剖面图","待核对","$INSUNITS","#97","3.2 m","确认识图结果"]) expect(html).toContain(text);
    expect(html).not.toMatch(/(<input|<textarea|应用到场景|确认建模)/);
    expect(lease.acknowledge()).toBe(true);
    expect(lease.acknowledge()).toBe(false);
    expect(render(lease)).toContain("未创建或修改模型");
  });
  it("shows just one targeted question when units conflict and height is missing",async()=>{
    const {reader}=live({...complete,units:{kind:"conflict",witnesses:[witness("#308","比例文字")]},height:{kind:"missing"}});
    const lease=await loadSheetPreview(reader);
    expect(lease.view()).toMatchObject({kind:"review",question:"unit-conflict"});
    expect(render(lease)).toContain("以哪一条原图比例或尺寸为准？");
    expect(render(lease)).not.toContain("哪一处标出了这层的标高");
    expect(render(lease)).not.toContain("确认识图结果");
    expect(lease.acknowledge()).toBe(false);
  });
  it("does not combine another elevation’s levels with a paired plan and section",async()=>{
    if(complete.height.kind!=="supported") throw Error("invalid fixture");
    const {reader}=live({...complete,height:{...complete.height,value:{...complete.height.value,verticalId:"V-1"}}});
    const lease=await loadSheetPreview(reader);
    expect(lease.view()).toMatchObject({kind:"review",question:"height"});
    expect(render(lease)).not.toContain("3.2 m");
    expect(lease.acknowledge()).toBe(false);
  });
  it("refuses a missing, unverified or cold-open source without pretending to identify the drawing",async()=>{
    const source=live();
    source.coldOpen();
    const read=vi.spyOn(source.reader,"read");
    for(const reader of [undefined,source.reader,live(null).reader]){
      const lease=await loadSheetPreview(reader);
      expect(lease.acknowledge()).toBe(false);
      expect(render(lease)).toContain("未识别图纸、未生成命令，也未发送请求");
      expect(render(lease)).not.toContain("确认识图结果");
    }
    expect(read).not.toHaveBeenCalled();
  });
  it("does not rebind a delayed read on same-path reopen, or keep an old confirmed preview after source change",async()=>{
    const source=live();
    let finish!:(value:DrawingSheetReadout)=>void;
    const pending=loadSheetPreview({...source.reader,read:()=>new Promise(resolve=>{finish=resolve;})});
    const original=await loadSheetPreview(source.reader);
    source.switchSource();
    finish(complete);
    const late=await pending;
    for(const lease of [late,original]){
      expect(lease.view()).toEqual({kind:"expired"});
      expect(lease.acknowledge()).toBe(false);
      expect(render(lease)).toContain("旧识别结果已作废");
      expect(render(lease)).not.toContain("首层平面");
    }
  });
  it("refuses a numeric unit without a traceable source record",async()=>{
    const {reader}=live({...complete,units:{kind:"supported",value:{name:"猜测米制",metresPerSourceUnit:1},witnesses:[]}});
    const lease=await loadSheetPreview(reader);
    expect(lease.acknowledge()).toBe(false);
    expect(render(lease)).not.toContain("猜测米制");
    expect(lease.view()).toMatchObject({kind:"review",question:"units"});
  });
  it("copies the reviewed payload rather than trusting mutable adapter/render state",async()=>{
    const payload=structuredClone(complete);
    const lease=await loadSheetPreview(live(payload).reader);
    if (payload.height.kind==="supported") payload.height.value.topMetres=303;
    const view=lease.view();
    if (view.kind==="review" && view.readout.height.kind==="supported") view.readout.height.value.topMetres=404;
    expect(render(lease)).not.toMatch(/303|404/);
    expect(render(lease)).toContain("3.2 m");
  });
});
