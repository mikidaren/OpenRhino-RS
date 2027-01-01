import { describe, expect, it } from "vitest";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import { archiveEntries, archiveLabel } from "./ghListItemArchive";
import { GH_GRAFT_TREE, GH_PATH_MAPPER, readStockTreeArchive } from "./ghStockTreeArchive";

const id = (n: number) => `71497f02-6565-4a26-9c1a-${String(n).padStart(12,"0")}`;
const item = (name:string, value:string|number, type=10, index?:number) =>
  `<item name="${name}" type_code="${type}"${index===undefined?"":` index="${index}"`}>${value}</item>`;
const chunk = (name:string, body:string, index?:number) =>
  `<chunk name="${name}"${index===undefined?"":` index="${index}"`}>${body}</chunk>`;
const object = (name:string,guid:string,n:number,fields:string) =>
  chunk("Object",item("GUID",guid,9)+item("Name",name)+chunk("Container",
    item("InstanceGuid",id(n),9)+item("Name",name)+item("NickName",name)+fields));
const sources=(...ids:number[])=>item("SourceCount",ids.length,3)+ids.map((n,i)=>item("Source",id(n),9,i)).join("");
const graft=(n:number,so:number,empty:boolean,isNull:boolean)=>object("Graft Tree",GH_GRAFT_TREE,n,
  item("IncludeEmptyLists",String(empty),1)+item("IncludeNullItems",String(isNull),1)+
  chunk("param_input",item("Name","Tree")+item("NickName","T")+item("InstanceGuid",id(n+100),9)+
    item("Access",2,3)+sources(...(so?[so]:[])),0)+
  chunk("param_output",item("Name","Tree")+item("NickName","T")+item("InstanceGuid",id(n+200),9)+
    item("Access",2,3)+sources(),0));
const mapper=(n:number,source:number)=>object("Path Mapper",GH_PATH_MAPPER,n,item("Access",2,3)+sources(source)+
  chunk("lexers",item("lexer_count",2,3)+item("source","{A}",10,0)+item("target","{17}[A]",10,0)+
    item("source","{A;B}",10,1)+item("target","{B}[A]",10,1)));
const document=(contents:string)=>`<Archive>${chunk("Definition",chunk("DefinitionObjects",contents))}</Archive>`;
const fixture=document(graft(1,0,false,true)+mapper(2,201)+graft(3,2,true,false));

describe("opaque stock Path Mapper and Graft Tree archives",()=>{
  it("keeps stock identities, private lexer rules and full wire directions through two reimports",()=>{
    let graph=parseGhxString(fixture).graph;
    for(let i=0;i<2;i++){
      const xml=exportBlueprintToGhx(graph).xml;
      for(const item of [GH_GRAFT_TREE,GH_PATH_MAPPER,"{17}[A]","{A;B}","{B}[A]"]) expect(xml).toContain(item);
      graph=parseGhxString(xml).graph;
      const tree=graph.nodes.filter(n=>n.label==="Graft Tree");
      expect(tree.map(n=>n.params.include_empty_lists)).toEqual([{kind:"Bool",value:false},{kind:"Bool",value:true}]);
      expect(tree.map(n=>n.params.include_null_items)).toEqual([{kind:"Bool",value:true},{kind:"Bool",value:false}]);
      const mapper=graph.nodes.find(n=>n.label==="Path Mapper")!;
      expect(mapper.kind).toBe("gh.unmapped");
      expect(mapper.params.access).toEqual({kind:"Float",value:2});
      expect(graph.wires.some(w=>w.from_node===tree[0].id&&w.from_pin==="tree"&&w.to_node===mapper.id)).toBe(true);
      expect(graph.wires.some(w=>w.from_node===mapper.id&&w.from_pin==="path_mapper"&&w.to_node===tree[1].id)).toBe(true);
    }
  });

  it("does not restore a deleted input or replace an edited output with its archived source",()=>{
    const {graph}=parseGhxString(fixture);
    graph.wires=graph.wires.filter(w=>w.to_node!==id(2)).map(w=>w.to_node===id(3)?
      {...w,from_node:id(1),from_pin:"tree"}:w);
    const xml=exportBlueprintToGhx(graph).xml;
    const cold=parseGhxString(xml).graph;
    const [first,last]=cold.nodes.filter(n=>n.label==="Graft Tree");
    const map=cold.nodes.find(n=>n.label==="Path Mapper")!;
    expect(cold.wires.every(w=>w.to_node!==map.id&&w.from_node!==map.id)).toBe(true);
    expect(cold.wires).toEqual([expect.objectContaining({from_node:first.id,to_node:last.id})]);
    expect(xml).toContain("{17}[A]");
  });
  it("exports updated opaque rule metadata, not the first-rule display summary",()=>{
    const {graph}=parseGhxString(fixture);
    const map=graph.nodes.find(n=>n.label==="Path Mapper")!;
    const archive=readStockTreeArchive(map.params.gh_stock_tree_archive)!;
    const lexers=archiveEntries(archive.container).find(n=>archiveLabel(n)==="lexers")!;
    const rules=archiveEntries(lexers);
    lexers.children=rules.filter(n=>n.attrs.index!=="1");
    rules.find(n=>archiveLabel(n)==="target"&&n.attrs.index==="0")!.text="{42}[A]";
    rules.find(n=>archiveLabel(n)==="lexer_count")!.text="1";
    map.params.gh_stock_tree_archive={kind:"String",value:JSON.stringify(archive.root)};
    const xml=exportBlueprintToGhx(graph).xml;
    expect(xml).toContain("{42}[A]");
    expect(xml).not.toContain("{17}[A]");
    expect(xml).not.toContain("{B}[A]");
  });

});
