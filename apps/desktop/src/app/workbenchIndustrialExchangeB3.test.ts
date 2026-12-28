import {describe,expect,it} from "vitest";
import {parseIndustrialExchange,collectIndustrialExportScope} from "./workbenchIndustrialExchangeB3";
describe("industrial native exchange",()=>{
  it("shares a native format and document unit across generic commands",()=>{
    expect(parseIndustrialExchange("ExportSTEP","Format=3DM Version=7","mm")).toEqual({format:"3dm",version:7,unit:"mm",selectedOnly:false});
    expect(parseIndustrialExchange("ExportSelected","IFC4","ft")).toEqual({format:"ifc",unit:"ft",selectedOnly:true});
    expect(parseIndustrialExchange("ExportSKP","SelectedOnly=Yes","m")).toEqual({format:"skp",unit:"m",selectedOnly:true});
    expect(parseIndustrialExchange("ExportSTEP","Schema=AP214","cm")).toEqual({format:"step",schema:"ap214",unit:"cm",selectedOnly:false});
  });
  it("requires an explicit geometry-only STEP assembly projection",()=>{
    expect(parseIndustrialExchange("ExportSTEP","Assembly=Geometry Schema=AP242 Unit=mm","m")).toEqual({
      format:"step",schema:"ap242",assembly:"geometry",unit:"mm",selectedOnly:false});
    expect(parseIndustrialExchange("ExportSTEP","Schema=AP242","m")).not.toHaveProperty("assembly");
    expect(parseIndustrialExchange("Export3DM","Assembly=Geometry","m")).toBeUndefined();
  });
  it("collects root ids including read-only Block occurrences without flattening",()=>{
    const view={documentId:"d",revision:9} as never;
    const s={view,group:{bodies:[{bodyId:"wall"}],curves:[{entityId:"line"}]},drawingOccurrences:["block"]} as never;
    expect(collectIndustrialExportScope(s,view)).toEqual(["wall","line","block"]);
    expect(collectIndustrialExportScope(s,{documentId:"d",revision:10} as never)).toEqual([]);
  });
});
it("reports the resolved actual exchange format for a generic Export alias",async()=>{
  const {routeIndustrialExportB3}=await import("./workbenchIndustrialExchangeB3");
  const lecture:string[]=[];const owner={documentId:"doc",controller:{canSave:()=>true},client:{send:async()=>({kind:"reply" as const,output:JSON.stringify({protocolVersion:2,documentId:"doc",revision:1,ok:false,error:{code:"exportRejected",message:"native refusal"}})})}};
  await routeIndustrialExportB3({spec:{name:"ExportSTEP"},rawArgs:"Format=3DM"},{exactV2:{active:()=>owner,current:()=>({documentId:"doc",revision:1})},exactPicks:{} as never,unit:"m",projectName:"building",lang:"en",log:(_level,message)=>lecture.push(message)});
  expect(lecture).toEqual(["Export 3DM: native refusal"]);
});
