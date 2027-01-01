import type { BlueprintGraph, Wire } from "../../types/blueprint";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";
import { describe,expect,it } from "vitest";
import { archiveEntries,archiveLabel,type ArchiveNode } from "./ghListItemArchive";
import { GH_AREA_GUID,GH_AREA_MISSING_SOURCE,inspectStockArea,readStockAreaArchive,stockAreaPin,stockAreaArchiveXml,stockAreaWireState } from "./ghStockAreaArchive";

const source="115292c3-0803-4d16-8dc3-c15431329faa";
const replacement="0d08a165-ab86-48af-8eb0-50adda7af8c0";
const instance="6ed3cf82-7ead-44a0-9fa0-df60df81fbbe";
const id=(pin:string,dir:string)=>`${dir}:${pin}`;
const item=(name:string,text:string,type="10"):ArchiveNode=>({tag:"item",attrs:{name,type},text,children:[]});
const chunk=(name:string,children:ArchiveNode[],index?:number):ArchiveNode=>(
  {tag:"chunk",attrs:{name,...(index===undefined?{}:{index:String(index)})},text:"",children}
);
const port=(tag:string,index:number,name:string,nick:string,extra:ArchiveNode[]=[])=>chunk(tag,
 [item("InstanceGuid","old-"+nick,"9"),item("Name",name),item("NickName",nick),...extra],index);
function fixture(extra:ArchiveNode[],nested=false,guid=GH_AREA_GUID) {
  const inputs=[port(nested?"InputParam":"param_input",0,"Geometry","G",extra)];
  const outputs=[port(nested?"OutputParam":"param_output",0,"Area","A"),port(nested?"OutputParam":"param_output",1,"Centroid","C")];
  return chunk("Object",[item("GUID",guid,"9"),item("Name","Area"),item("ArchiveVersion","8.23.7","80"),
    chunk("Container",[item("InstanceGuid",instance,"9"),item("Name","Area"),item("NickName","Area"),
      chunk("Attributes",[item("Pivot","3,7","31"),item("Bounds","3,7,44,24","35")]),
      ...(nested?[chunk("ParameterData",[...inputs,...outputs])]:[...inputs,...outputs]),
    ]),
  ]);
}
describe("stock Area archive only",()=>{
  it("retains exact stock identity and separate Geometry, Area, and Centroid addresses",()=>{
    const a=inspectStockArea(fixture([item("Source",source,"9"),item("SourceCount","1","3")]))!;
    expect(a.sources).toEqual([source]);
    expect(a.expected).toBe(1);
    expect([...a.inputs.keys()]).toEqual(["geometry"]);
    expect([...a.outputs.keys()]).toEqual(["area","centroid"]);
    expect(stockAreaPin(2,"out")).toBe("out_2");
    const xml=stockAreaArchiveXml(a,0,instance,[1,2],id,()=>[replacement],false);
    expect(xml).toContain(GH_AREA_GUID);
    for(const addr of ["in:geometry","out:area","out:centroid"])expect(xml).toContain(`>${addr}<`);
    expect(xml).not.toContain(source);
    expect(xml).toContain(replacement);
    expect(xml).toContain('<X>1</X><Y>2</Y><W>44</W><H>24</H>');
  });

  it("only accepts the stock original GUID, keeps raw version/mapping and preserves ordered current multiple sources",()=>{
    expect(inspectStockArea(fixture([],false,instance))).toBeUndefined();
    const a=readStockAreaArchive({kind:"String",value:JSON.stringify(fixture([item("Mapping","2","3"),
      item("Source",source,"9"),item("SourceCount","1","3")],true))})!;
    const xml=stockAreaArchiveXml(a,0,instance,[0,0],id,()=>[replacement,instance],false);
    expect(xml).toContain("ParameterData");
    expect(xml).toContain("InputParam");
    expect(xml).toContain("ArchiveVersion");
    expect(xml).toContain('<Major>8</Major><Minor>23</Minor><Revision>7</Revision>');
    expect(xml).toContain("Mapping");
    expect(xml).not.toContain(source);
    expect(xml.indexOf(replacement)).toBeLessThan(xml.lastIndexOf(instance));
  });

  it("drops deleted live sources but keeps distinct missing provenance until the source set really changes",()=>{
    const raw=fixture([item("Source",source,"9"),item("SourceCount","1","3")]);
    const a=inspectStockArea(raw)!;
    const container=archiveEntries(raw).find(n=>archiveLabel(n)==="Container")!;
    container.children.push(item(GH_AREA_MISSING_SOURCE,JSON.stringify([source])));
    expect(inspectStockArea(raw)?.missing).toBe(true);
    archiveEntries(a.inputs.get("geometry")!).find(n=>archiveLabel(n)==="Source")!.text=replacement;
    expect(inspectStockArea(raw)?.missing).toBe(false);
    const removed=stockAreaArchiveXml(a,0,instance,[0,0],id,()=>[],false);
    expect(removed).not.toContain(source);
    expect(removed).not.toContain(replacement);
    expect(removed).not.toContain(GH_AREA_MISSING_SOURCE);
  });
});


describe("stock Area whole GHX round trip",() => {
  it("keeps distinct Area/Centroid outputs and a shared source, then honors deletion and rewiring",() => {
    const wire=(from_node:string,from_pin:string,to_node:string,to_pin:string):Wire=>({
      id:`${from_node}:${from_pin}:${to_node}:${to_pin}`,from_node,from_pin,to_node,to_pin,
    });
    const live=wire("curve","curve","stock1","geometry");
    const raw=JSON.stringify(fixture([item("Source",source,"9"),item("SourceCount","1","3"),item("Mapping","2","3")]));
    const graph:BlueprintGraph={version:"1",name:"Area test",description:"Archive not XY section",nodes:[
      {id:"curve",kind:"gh.unmapped",position:[1,1],params:{}},
      {id:"curve2",kind:"gh.unmapped",position:[2,2],params:{}},
      ...["stock1","stock2"].map(id=>({id,kind:"gh.unmapped",position:[0,0] as [number,number],
        params:{gh_stock_area_original:{kind:"String" as const,value:raw}}})),
      {id:"number",kind:"math.make_vec3",position:[0,1],params:{}},
      {id:"solid",kind:"solid.sphere",position:[0,2],params:{}},
    ],wires:[live,wire("curve","curve","stock2","geometry"),wire("stock1","area","number","x"),
      wire("stock1","centroid","solid","center")]};
    const round=(g:BlueprintGraph)=>parseGhxString(exportBlueprintToGhx(g).xml).graph;
    const areas=(g:BlueprintGraph)=>g.nodes.filter(n=>n.params.gh_stock_area_original);
    let next=graph;
    for(let i=0;i<2;i++){
      next=round(next);
      const [a,b]=areas(next);
      expect(a.kind).toBe("gh.unmapped");
      expect(readStockAreaArchive(a.params.gh_stock_area_original)?.expected).toBe(1);
      const inputs=next.wires.filter(w=>[a.id,b.id].includes(w.to_node));
      expect(inputs.map(w=>w.to_pin)).toEqual(["geometry","geometry"]);
      expect(new Set(inputs.map(w=>`${w.from_node}:${w.from_pin}`)).size).toBe(1);
      expect(next.wires.filter(w=>w.from_node===a.id).map(w=>[w.from_pin,w.to_pin]).sort())
        .toEqual([["area","x"],["centroid","center"]]);
    }
    graph.nodes[2].params.gh_stock_area_missing={kind:"String",value:stockAreaWireState([live])};
    expect(areas(round(graph))[0].params.gh_stock_area_missing).toBeDefined();
    graph.wires=graph.wires.filter(w=>w!==live);
    const deleted=round(round(graph));
    const [a]=areas(deleted);
    expect(a.params.gh_stock_area_missing).toBeUndefined();
    expect(readStockAreaArchive(a.params.gh_stock_area_original)?.sources).toEqual([]);
    expect(deleted.wires.some(w=>w.to_node===a.id)).toBe(false);
    graph.wires.push(wire("curve2","curve","stock1","geometry"));
    const rewired=round(round(graph));
    const [edited,unchanged]=areas(rewired);
    expect(edited.params.gh_stock_area_missing).toBeUndefined();
    expect(rewired.wires.find(w=>w.to_node===edited.id)?.from_node)
      .not.toBe(rewired.wires.find(w=>w.to_node===unchanged.id)?.from_node);
    expect(readStockAreaArchive(edited.params.gh_stock_area_original)?.sources).toHaveLength(1);
  });

  it("does not intercept a non-stock GHX Area alias",() => {
    const alias=inspectStockArea(fixture([]))!;
    const xml=stockAreaArchiveXml(alias,0,instance,[0,0],id,()=>[],false).replace(GH_AREA_GUID,replacement);
    const result=parseGhxString(`<Archive><chunk name="DefinitionObjects">${xml}</chunk></Archive>`).graph;
    expect(result.nodes.find(n=>n.id===instance)!.kind).toBe("math.section_props_2d");
    expect(result.nodes.find(n=>n.id===instance)!.params.gh_stock_area_original).toBeUndefined();
  });
});
it("lowers only a proven scalar Circle source, preserving stock Area identity and unsupported BRep archival",()=>{
 const raw=JSON.stringify(fixture([item("Source",source,"9"),item("SourceCount","1","3")]));
 const graph:BlueprintGraph={version:"1",name:"Native area",description:"",nodes:[
   {id:"circle",kind:"curve.circle",position:[0,0],params:{radius:{kind:"Float",value:2}}},
   {id:"box",kind:"solid.box",position:[0,200],params:{}},
   ...["circle-area","body-area"].map(id=>({id,kind:"gh.unmapped",position:[200,0] as [number,number],params:{gh_stock_area_original:{kind:"String" as const,value:raw}}})),
   {id:"centroid",kind:"solid.sphere",position:[400,0],params:{}},
   {id:"area",kind:"math.make_vec3",position:[400,200],params:{}},
 ],wires:[
   {id:"circle",from_node:"circle",from_pin:"curve",to_node:"circle-area",to_pin:"geometry"},
   {id:"box",from_node:"box",from_pin:"geometry",to_node:"body-area",to_pin:"geometry"},
   {id:"c",from_node:"circle-area",from_pin:"centroid",to_node:"centroid",to_pin:"center"},
   {id:"a",from_node:"circle-area",from_pin:"area",to_node:"area",to_pin:"x"},
 ]};
 let current=graph;
 for(let i=0;i<2;i++){
   const xml=exportBlueprintToGhx(current).xml;expect(xml).toContain(GH_AREA_GUID);
   current=parseGhxString(xml).graph;
   const [native,opaque]=current.nodes.filter(n=>n.params.gh_stock_area_original);
   expect(native.kind).toBe("math.section_props_2d");expect(opaque.kind).toBe("gh.unmapped");
   expect(current.wires.filter(w=>w.to_node===native.id).map(w=>w.to_pin)).toEqual(["curve"]);
   expect(current.wires.filter(w=>w.to_node===opaque.id).map(w=>w.to_pin)).toEqual(["geometry"]);
   expect(current.wires.filter(w=>w.from_node===native.id).map(w=>[w.from_pin,w.to_pin]).sort()).toEqual([["area","x"],["centroid","center"]]);
 }
});
