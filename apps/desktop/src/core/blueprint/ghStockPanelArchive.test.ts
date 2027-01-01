import { describe, expect, it } from "vitest";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import { GH_PANEL_GUID } from "./ghStockPanelArchive";

const id=(n:number)=>`45271983-057d-4d03-91f4-${String(n).padStart(12,"0")}`;
const item=(name:string,value:string|number,type=10,index?:number)=>
  `<item name="${name}" type_code="${type}"${index===undefined?"":` index="${index}"`}>${value}</item>`;
const ch=(name:string,body:string,index?:number)=>
  `<chunk name="${name}"${index===undefined?"":` index="${index}"`}>${body}</chunk>`;
const obj=(guid:string,name:string,n:number,body:string)=>ch("Object",item("GUID",guid,9)+item("Name",name)+
  ch("Container",item("InstanceGuid",id(n),9)+item("Name",name)+item("NickName",name)+body));
const src=(n:number,i=0)=>item("Source",id(n),9,i);
const panel=(n:number,text:string,body="")=>obj(GH_PANEL_GUID,"Panel",n,
  item("UserText",text)+ch("PanelProperties",item("Multiline","False",1)+item("DrawPaths","True",1))+body);
const fixture=(body:string)=>`<Archive>${ch("Definition",ch("DefinitionObjects",body))}</Archive>`;
const load=(body:string)=>parseGhxString(fixture(body)).graph;
const cold=(g:ReturnType<typeof load>)=>parseGhxString(exportBlueprintToGhx(g).xml).graph;
const panels=(g:ReturnType<typeof load>)=>g.nodes.filter(n=>n.label==="Panel");
const sphere=(n:number,source:number)=>obj("dabc854d-f50e-408a-b001-d043c7de151d","Sphere",n,
  ch("param_input",item("Name","Radius")+item("NickName","R")+item("InstanceGuid",id(n+100),9)+src(source),1)+
  ch("param_output",item("Name","Sphere")+item("InstanceGuid",id(n+200),9),0));

describe("stock Grasshopper Panel archive",()=>{
  it("keeps exact CRLF, empty rows, whitespace and numeric-looking text without casting",()=>{
    const text="  007\r\n\r\n&lt;frame&gt; &amp; A\n";
    const graph=load(panel(1,text));
    const xml=exportBlueprintToGhx(graph).xml;
    expect(xml).toContain(GH_PANEL_GUID);
    expect(xml).toContain("&#13;\n&#13;\n");
    const round=panels(cold(cold(graph)))[0];
    expect(round.kind).toBe("gh.unmapped");
    expect(round.params.user_text).toEqual({kind:"String",value:"  007\r\n\r\n<frame> & A\n"});
  });

  it("keeps authored text and a typed opaque tree separately, including an empty branch and blank item",()=>{
    const tree=ch("PersistentData",item("Count",2,3)+
      ch("Branch",item("Path","{2;4}")+item("Count",2,3)+
        ch("Item",item("String","001"),0)+ch("Item",item("String",""),1),0)+
      ch("Branch",item("Path","{9;0}")+item("Count",0,3),1));
    const g=load(panel(1,"009",tree)+sphere(2,1));
    const xml=exportBlueprintToGhx(g).xml;
    for(const token of ["{2;4}","{9;0}",'type_code="10">001','type_code="10"></item>']) expect(xml).toContain(token);
    const n=panels(cold(cold(g)))[0];
    expect(n.kind).toBe("gh.unmapped");
    expect(n.params.user_text).toEqual({kind:"String",value:"009"});
    expect(n.params.value).toBeUndefined();
    expect(n.params.gh_panel_persistent.kind).toBe("String");
  });

  it("roundtrips transparent relay fanout and exports current text and edited connections",()=>{
    const relay=obj("b6236720-8d88-4289-93c3-ac4c99f9b97b","Relay",2,src(1));
    const g=load(panel(1,"007")+relay+panel(3,"sink A",src(2))+panel(4,"sink B",src(2)));
    expect(g.wires.filter(w=>w.from_node===id(1))).toHaveLength(2);
    const n=g.nodes.find(n=>n.id===id(1))!;
    n.params.user_text={kind:"String",value:""};
    g.wires=g.wires.filter(w=>w.to_node!==id(3));
    const r=cold(cold(g)), [author,a,b]=panels(r);
    expect(author.params.user_text).toEqual({kind:"String",value:""});
    expect(r.wires).toEqual([expect.objectContaining({from_node:author.id,to_node:b.id})]);
    expect(r.wires.every(w=>w.to_node!==a.id)).toBe(true);
  });

  it("never promotes dormant numeric text when the archived live source is unresolved",()=>{
    for(const body of [item("SourceCount",1,3),item("SourceCount",1,3)+src(99)]){
      const r=cold(cold(load(panel(1,"007",body)+sphere(2,1))));
      expect(panels(r)[0].kind).toBe("gh.unmapped");
      expect(panels(r)[0].params.gh_panel_unresolved_count).toEqual({kind:"Int",value:1});
      expect(panels(r)[0].params.value).toBeUndefined();
    }
  });

  it("does not turn a text Panel into a number by dropping an unresolved authored consumer",()=>{
    const original=fixture(panel(1,"007")+sphere(2,1)).replace("</Archive>",
      `<Wire From="${id(1)}" To="${id(99)}" FromIndex="0"/></Archive>`);
    const g=parseGhxString(original).graph;
    expect(panels(g)[0].kind).toBe("gh.unmapped");
    const r=cold(cold(g));
    expect(panels(r)[0].kind).toBe("gh.unmapped");
    expect(panels(r)[0].params.gh_panel_unresolved_consumer).toEqual({kind:"Bool",value:true});
  });

  it("preserves the existing native mapping of a scalar Panel qualified by its consumer",()=>{
    const g=load(panel(1,"  +2.50e-1  ")+sphere(2,1));
    expect(g.nodes.find(n=>n.kind==="input.float_literal")?.params.value).toEqual({kind:"Float",value:0.25});
    expect(cold(g).nodes.find(n=>n.kind==="input.float_literal")?.params.value).toEqual({kind:"Float",value:0.25});
  });
});
