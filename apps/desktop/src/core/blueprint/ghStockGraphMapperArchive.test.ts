import { describe, expect, it } from "vitest";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import { archiveEntries, archiveLabel } from "./ghListItemArchive";
import { GH_GRAPH_MAPPER_GUID, readStockGraphMapperArchive } from "./ghStockGraphMapperArchive";

const guid=(n:number)=>`1af6b439-cb91-42a9-9e8a-${String(n).padStart(12,"0")}`;
const item=(name:string,v:string|number,type=10,index?:number)=>
  `<item name="${name}" type_code="${type}"${index===undefined?"":` index="${index}"`}>${v}</item>`;
const ch=(name:string,body:string)=>`<chunk name="${name}">${body}</chunk>`;
const mapper=(id:number,name:string,kind:string,graph:string,src:number[]=[],domain=[-3,7,8,-2])=>
  ch("Object",item("GUID",GH_GRAPH_MAPPER_GUID,9)+item("Name","Graph Mapper")+ch("Container",
    item("InstanceGuid",guid(id),9)+item("Name","Graph Mapper")+item("NickName",name)+item("SourceCount",src.length,3)+
    src.map((i,j)=>item("Source",guid(i),9,j)).reverse().join("")+
    ch("LocalGraph",item("LockGrips","True",1)+ch("Domain",["x0","x1","y0","y1"].map((k,i)=>item(k,domain[i],6)).join(""))+
      ch("Graph",item("container_name",kind)+graph))));
const gBezier=item("container_id","7026a6d2-9b94-4314-b6d3-6850eff942fe",9)+
  [0,.44,.517,1].map((x,i)=>item("cpx",x,6,i)).join("")+[0,.317,.896,1].map((x,i)=>item("cpy",x,6,i)).join("");
const gSine=item("container_id","7d54f77a-a866-49ed-95eb-b1f9fb25a1f1",9)+
  ch("Equation",item("px",0,6,0)+item("px",1,6,1)+item("py",0,6,0)+item("py",1,6,1));
const load=(s:string)=>parseGhxString(`<Archive>${ch("DefinitionObjects",s)}</Archive>`).graph;
const fixture=()=>load(mapper(1,"Bezier source","Bezier",gBezier)+
 mapper(2,"Sine source","Sine",gSine)+mapper(3,"Receiver","Sine",gSine,[1,2])+mapper(4,"Fanout","Bezier",gBezier,[1]));
const cold=(g:ReturnType<typeof load>)=>parseGhxString(exportBlueprintToGhx(g).xml).graph;

const nickname=(node:ReturnType<typeof load>["nodes"][number]|undefined)=>{
  const mapper=readStockGraphMapperArchive(node?.params.gh_stock_graph_mapper_archive);
  return mapper&&archiveEntries(mapper.container).find(p=>archiveLabel(p)==="NickName")?.text;
};

describe("stock Graph Mapper archive",()=>{
  it("keeps independent X/Y domains, raw grip pairs and equation fields through two reimports",()=>{
    const graph=fixture();
    expect(graph.wires.filter(w=>w.to_node===guid(3)).map(w=>w.from_node)).toEqual([guid(1),guid(2)]);
    const xml=exportBlueprintToGhx(graph).xml;
    for(const value of [GH_GRAPH_MAPPER_GUID,"LocalGraph","LockGrips","container_id","0.317","0.896","Equation"])
      expect(xml).toContain(value);
    const r=cold(cold(graph));
    const imported=r.nodes.filter(n=>n.params.gh_stock_graph_mapper_archive);
    expect(imported).toHaveLength(4);
    expect(imported.every(n=>n.kind==="gh.unmapped")).toBe(true);
    const receiver=imported.find(n=>nickname(n)==="Receiver")!;
    expect(r.wires.filter(w=>w.to_node===receiver.id).map(w=>nickname(r.nodes.find(n=>n.id===w.from_node))))
      .toEqual(["Bezier source","Sine source"]);
    const a=readStockGraphMapperArchive(receiver.params.gh_stock_graph_mapper_archive)!;
    const local=archiveEntries(a.container).find(n=>archiveLabel(n)==="LocalGraph")!;
    const domain=archiveEntries(local).find(n=>archiveLabel(n)==="Domain")!;
    expect(archiveEntries(domain).map(n=>n.text)).toEqual(["-3","7","8","-2"]);
  });

  it("keeps edited grips and live fanout without resurrecting removed wire entries",()=>{
    const graph=fixture();
    graph.wires=graph.wires.filter(w=>!(w.from_node===guid(1)&&w.to_node===guid(3)));
    const n=graph.nodes.find(n=>n.id===guid(1))!;
    const a=readStockGraphMapperArchive(n.params.gh_stock_graph_mapper_archive)!;
    const local=archiveEntries(a.container).find(n=>archiveLabel(n)==="LocalGraph")!;
    const curve=archiveEntries(local).find(n=>archiveLabel(n)==="Graph")!;
    archiveEntries(curve).find(n=>archiveLabel(n)==="cpy"&&n.attrs.index==="1")!.text="0.412";
    n.params.gh_stock_graph_mapper_archive={kind:"String",value:JSON.stringify(a.root)};
    const r=cold(cold(graph));
    const source=r.nodes.find(n=>nickname(n)==="Bezier source")!;
    expect(r.wires.filter(w=>w.from_node===source.id).map(w=>nickname(r.nodes.find(n=>n.id===w.to_node)))).toEqual(["Fanout"]);
    expect(source.params.gh_stock_graph_mapper_archive).toEqual(expect.objectContaining({value:expect.stringContaining("0.412")}));
  });
});
