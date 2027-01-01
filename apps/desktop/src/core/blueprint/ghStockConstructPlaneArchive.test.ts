import type { BlueprintGraph, NodeInstance, Wire } from "../../types/blueprint";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";
import { describe,expect,it } from "vitest";
import { archiveEntries,archiveLabel,type ArchiveNode } from "./ghListItemArchive";
import { GH_CONSTRUCT_PLANE_GUID,GH_CONSTRUCT_PLANE_MISSING,inspectStockConstructPlane,
  readStockConstructPlaneArchive,stockConstructPlaneXml } from "./ghStockConstructPlaneArchive";
const item=(name:string,text:string,type="10",index?:number):ArchiveNode=>({tag:"item",attrs:{name,type,
  ...(index===undefined?{}:{index:String(index)})},text,children:[]});
const chunk=(name:string,children:ArchiveNode[],index?:number):ArchiveNode=>({tag:"chunk",attrs:{name,
  ...(index===undefined?{}:{index:String(index)})},text:"",children});
const source="f4e7ba34-761a-4fcc-8b82-6218d440a997";
const replacement="8f4f940c-28f2-4f8d-8c03-aeef6a3cb298";
const owner="a38bc394-83d6-4db9-92ee-9e4455bf4ec0";
const guid=(p:string,d:string)=>`${d}:${p}`;
const branch=(path:string,data:ArchiveNode[],index=0)=>chunk("Branch",[
  item("Path",path),item("Count",String(data.length),"3"),...data.map((v,i)=>chunk("Item",[v],i)),
],index);
const data=(...rows:ArchiveNode[])=>chunk("PersistentData",[item("Count",String(rows.length),"3"),...rows]);
const v=(label:string,value:string)=>item(label,value,"51");
const port=(tag:string,pin:string,nick:string,slots:ArchiveNode[],i:number)=>chunk(tag,[
  item("InstanceGuid","old-"+nick,"9"),item("Name",pin),item("NickName",nick),...slots,
],i);
const stock=(o:ArchiveNode[],x:ArchiveNode[],y:ArchiveNode[],nested=false)=>{
 const ins=nested?"InputParam":"param_input",out=nested?"OutputParam":"param_output";
 const ports=[port(ins,"Origin","O",o,0),port(ins,"X-Axis","X",x,1),port(ins,"Y-Axis","Y",y,2),port(out,"Plane","Pl",[],0)];
 return chunk("Object",[item("GUID",GH_CONSTRUCT_PLANE_GUID,"9"),item("Name","Construct Plane"),chunk("Container",[
   item("InstanceGuid",owner,"9"),item("NickName","Construct Plane"),...(nested?[chunk("ParameterData",ports)]:ports),
 ])]);
};
describe("Construct Plane archival frame intake",()=>{
 it("keeps O as Point and independently preserves legitimate skew X/Y without normalizing or reselecting axes",()=>{
   const a=inspectStockConstructPlane(stock([data(branch("{0}",[v("Coordinate","4,-3,7")]))],
     [data(branch("{0}",[v("vector","3,0,3")]))],[data(branch("{0}",[v("vector","1,2,4")]))]))!;
   expect(a.dormant).toEqual({origin:{x:4,y:-3,z:7},x_axis:{x:3,y:0,z:3},y_axis:{x:1,y:2,z:4}});
   const xml=stockConstructPlaneXml(a,0,owner,[0,0],guid,()=>[],new Set());
   expect(xml).toContain(GH_CONSTRUCT_PLANE_GUID);
   for(const addr of ["in:origin","in:x_axis","in:y_axis","out:plane"])expect(xml).toContain(`>${addr}<`);
   expect(xml).toContain("<X>3</X><Y>0</Y><Z>3</Z>");
   expect(xml).toContain("<X>1</X><Y>2</Y><Z>4</Z>");
   expect(xml).toContain('name="Coordinate"');
 });
 it("keeps type51 multi-branches raw; no first datum, no missing default, no Vector used as a Point",()=>{
   const a=inspectStockConstructPlane(stock([data(branch("{0}",[v("vector","4,-3,7")]))],
     [data(branch("{2;4}",[v("vector","3,0,3"),v("vector","3,0,3")]),branch("{3}",[],1))],[],true))!;
   expect(a.dormant).toEqual({origin:undefined,x_axis:undefined,y_axis:undefined});
   const xml=stockConstructPlaneXml(a,0,owner,[0,0],guid,()=>[],new Set());
   expect(xml).toContain("ParameterData");
   expect(xml).toContain("{2;4}");expect(xml).toContain("{3}");
   expect(xml.match(/<X>3<\/X><Y>0<\/Y><Z>3<\/Z>/g)).toHaveLength(2);
 });
 it("writes only current input instance wires and scopes missing provenance to the original affected socket",()=>{
   const root=stock([item("SourceCount","1","3"),item("Source",source,"9")],[],[]);
   const a=readStockConstructPlaneArchive({kind:"String",value:JSON.stringify(root)})!;
   expect(a.expectedSources.get("origin")).toBe(1);
   const changed=stockConstructPlaneXml(a,1,owner,[1,2],guid,pin=>pin==="origin"?[replacement]:[],new Set(["x_axis"]));
   expect(changed).not.toContain(source);expect(changed).toContain(replacement);expect(changed).toContain(GH_CONSTRUCT_PLANE_MISSING);
   const gone=stockConstructPlaneXml(a,1,owner,[1,2],guid,()=>[],new Set());
   expect(gone).not.toContain(source);expect(gone).not.toContain(GH_CONSTRUCT_PLANE_MISSING);
   const container=archiveEntries(a.root).find(n=>archiveLabel(n)==="Container")!;
   container.children.push(item(GH_CONSTRUCT_PLANE_MISSING,JSON.stringify({origin:[source],x_axis:[]})));
   expect([...inspectStockConstructPlane(a.root)!.missing]).toEqual(["origin","x_axis"]);
   archiveEntries(a.inputs.get("origin")!).find(p=>archiveLabel(p)==="Source")!.text=replacement;
   expect([...inspectStockConstructPlane(a.root)!.missing]).toEqual(["x_axis"]);
 });
});

describe("Construct Plane complete GHX",()=>{
 it("round trips exact input and output addresses, preserving a shared producer socket and dormant triples",()=>{
   const a=stock([data(branch("{0}",[v("Coordinate","4,-3,7")]))],
     [data(branch("{0}",[v("vector","3,0,3")]))],[data(branch("{0}",[v("vector","1,2,4")]))]);
   const wire=(from_node:string,from_pin:string,to_node:string,to_pin:string):Wire=>({
     id:[from_node,from_pin,to_node,to_pin].join(":"),from_node,from_pin,to_node,to_pin,
   });
   const stockNode:NodeInstance={id:"stock",kind:"gh.unmapped",position:[1,2],
     params:{gh_stock_construct_plane_original:{kind:"String",value:JSON.stringify(a)}}};
   const origin=wire("divide","points","stock","origin"), x=wire("divide","gh_divide_tangents","stock","x_axis");
   const y=wire("cross","vector","stock","y_axis");
   const graph:BlueprintGraph={version:"1",name:"Frame archive",description:"authored skew frame",nodes:[
     {id:"divide",kind:"list.curve_divide",position:[0,0],params:{}},
     {id:"cross",kind:"gh.unmapped",position:[0,1],params:{}},stockNode,
     {id:"consumer1",kind:"gh.unmapped",position:[2,0],params:{}},
     {id:"consumer2",kind:"gh.unmapped",position:[2,1],params:{}},
   ],wires:[origin,x,y,wire("stock","plane","consumer1","plane"),wire("stock","plane","consumer2","vector_a"),
     wire("divide","points","consumer2","points"),wire("divide","gh_divide_tangents","consumer1","tangents")]};
   const round=(g:BlueprintGraph)=>parseGhxString(exportBlueprintToGhx(g).xml).graph;
   const id=(g:BlueprintGraph)=>g.nodes.find(n=>n.params.gh_stock_construct_plane_original)!.id;
   const original=round(round(graph)), i=id(original);
   const inputs=original.wires.filter(w=>w.to_node===i).map(w=>[w.from_pin,w.to_pin]).sort();
   expect(inputs).toEqual([["gh_divide_tangents","x_axis"],["points","origin"],["vector","y_axis"]]);
   expect(original.wires.filter(w=>w.from_node===i).map(w=>[w.from_pin,w.to_pin]).sort())
     .toEqual([["plane","plane"],["plane","vector_a"]]);
   graph.wires=graph.wires.filter(w=>w!==y);
   const deleted=round(round(graph)), d=id(deleted);
   expect(deleted.wires.some(w=>w.to_node===d&&w.to_pin==="y_axis")).toBe(false);
   const archived=readStockConstructPlaneArchive(deleted.nodes.find(n=>n.id===d)!.params.gh_stock_construct_plane_original)!;
   expect(archived.dormant.y_axis).toEqual({x:1,y:2,z:4});
   graph.wires.push({...y,from_node:x.from_node,from_pin:x.from_pin});
   const changed=round(round(graph)), c=id(changed);
   const [aX,aY]=["x_axis","y_axis"].map(pin=>changed.wires.find(w=>w.to_node===c&&w.to_pin===pin)!);
   expect([aX.from_node,aX.from_pin]).toEqual([aY.from_node,aY.from_pin]);
 });

 it("keeps named non-stock normal planes out of the Construct Plane archive",()=>{
   const orig=stock([],[],[]);
   const archive=inspectStockConstructPlane(orig)!;
   const xml=stockConstructPlaneXml(archive,0,owner,[0,0],guid,()=>[],new Set()).replace(GH_CONSTRUCT_PLANE_GUID,replacement).replace(/>Construct Plane</g,">Plane<");
   const graph=parseGhxString(`<Archive><chunk name="DefinitionObjects">${xml}</chunk></Archive>`).graph;
   const normal=graph.nodes.find(n=>n.id===owner)!;
   expect(normal.kind).toBe("input.plane");
   expect(normal.params.gh_stock_construct_plane_original).toBeUndefined();
 });
});
