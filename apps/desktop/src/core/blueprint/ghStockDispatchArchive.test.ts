import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import {describe,expect,it} from "vitest";
import {archiveEntries,archiveLabel,xmlChunk,type ArchiveNode} from "./ghListItemArchive";
import {GH_DISPATCH_GUID,GH_DISPATCH_MISSING_SOURCE,inspectStockDispatch,readStockDispatchArchive,
  stockDispatchArchiveXml,stockDispatchMask} from "./ghStockDispatchArchive";

const field=(name:string,text:string,type="10",index?:number):ArchiveNode=>({
 tag:"item",attrs:{name,type,...(index===undefined?{}:{index:String(index)})},text,children:[],
});
const chunk=(name:string,children:ArchiveNode[],index?:number):ArchiveNode=>({
 tag:"chunk",attrs:{name,...(index===undefined?{}:{index:String(index)})},text:"",children,
});
const branch=(path:string,data:ArchiveNode[],index=0)=>chunk("Branch",[
 field("Path",path),field("Count",String(data.length),"3"),...data.map((d,i)=>chunk("Item",[d],i)),
],index);
const persisted=(...branches:ArchiveNode[])=>chunk("PersistentData",[field("Count",String(branches.length),"3"),...branches]);
const b=(flag:boolean)=>field("boolean",flag?"True":"False","1");
const old="4eed2ce0-cf7f-487b-b15c-159518190030", now="2ef2b674-cdff-4692-9b78-85d0c50d4064",
  extra="47b3f93e-359f-4fde-b2fe-a09b23c73789", id="dd909679-4e49-4c92-a8c1-b99a5c4413e5";
const address=(p:string,d:string)=>[d,p].join(":");
const fixture=(pattern:ArchiveNode[],label=GH_DISPATCH_GUID,nested=false)=>chunk("Object",[
 field("GUID",label,"9"),chunk("Container",[field("InstanceGuid",id,"9"),
   ...(nested?[chunk("ParameterData",ports(nested,pattern))]:ports(nested,pattern)),
 ]),
]);
function ports(nested:boolean,pattern:ArchiveNode[]){
 const a=nested?"InputParam":"param_input", z=nested?"OutputParam":"param_output";
 return [chunk(a,[field("Name","List"),field("SourceCount","1","3"),field("Source",old,"9")],0),
   chunk(a,[field("Name","Dispatch pattern"),...pattern],1),
   chunk(z,[field("Name","List A"),field("NickName","A")],0),
   chunk(z,[field("Name","List B"),field("NickName","B")],1)];
}
const mask=()=>persisted(branch("{0}",[b(false),b(true)]));

describe("stock Dispatch archive, independent of ordinary dispatch",()=>{
 it("decodes the original primitive Bool list and typed inversion while keeping A and B independent",()=>{
  expect(inspectStockDispatch(fixture([],now))).toBeUndefined();
  const ar=readStockDispatchArchive({kind:"String",value:JSON.stringify(fixture([mask(),field("InvertBooleans","True","1")]))})!;
  expect(stockDispatchMask(ar)).toEqual({kind:"flat",authored:{kind:"flat",path:"{0}",value:[false,true]},
   inversion:true,effective:[true,false]});
  expect([...ar.outputs.keys()]).toEqual(["list_a","list_b"]);
  const xml=stockDispatchArchiveXml(ar,0,id,[0,0],address,p=>p==="list"?[now]:[],new Set(),false);
  for(const value of ["in:list","in:pattern","out:list_a","out:list_b",now])expect(xml).toContain(value);
  expect(xml).toMatch(/name="InvertBooleans"[^>]*>False</);
  expect(xml.match(/name="boolean"[^>]*>(True|False)</g)).toHaveLength(2);
  expect(xml).not.toContain(old);
 });

 it("never promotes a dormant mask when a live, unknown, multiple or archive-level source is present",()=>{
  const archived=inspectStockDispatch(fixture([mask(),field("SourceCount","2","3"),field("Source",now,"9")],undefined,true))!;
  expect(stockDispatchMask(archived)).toEqual({kind:"connected",authored:{kind:"flat",path:"{0}",value:[false,true]},
   inversion:false,sources:[now],expected:2});
  const explicit=inspectStockDispatch(fixture([mask()]))!;
  expect(stockDispatchMask(explicit,true)).toMatchObject({kind:"connected",sources:[],expected:1});
  expect(stockDispatchMask(explicit)).toMatchObject({kind:"flat",effective:[false,true]});
  const xml=stockDispatchArchiveXml(archived,0,id,[0,0],address,p=>p==="pattern"?[extra,now]:[],new Set());
  expect(xml.indexOf(extra)).toBeLessThan(xml.indexOf(now));expect(xml).not.toContain(old);
 });

 it("retains empty, branched, non-Bool and transformed masks instead of inventing the ordinary alternating behavior",()=>{
  const read=(values:ArchiveNode[])=>stockDispatchMask(inspectStockDispatch(fixture(values))!);
  expect(read([])).toMatchObject({kind:"absent"});
  expect(read([persisted(branch("{0}",[]))])).toMatchObject({kind:"raw"});
  expect(read([persisted(branch("{0}",[b(true)]),branch("{2;4}",[],1))])).toMatchObject({kind:"raw"});
  expect(read([persisted(branch("{0}",[field("boolean","False","10")]))])).toMatchObject({kind:"raw"});
  expect(read([mask(),field("InvertBooleans","True","10")])).toMatchObject({kind:"raw"});
  expect(read([mask(),field("Mapping","2","3")])).toMatchObject({kind:"raw"});
  expect(read([mask(),field("Reverse","True","1")])).toMatchObject({kind:"raw"});
 });

 it("handles unresolved-source provenance without reviving a deleted connection",()=>{
  const root=fixture([mask(),field("SourceCount","1","3"),field("Source",old,"9")]);
  const ar=inspectStockDispatch(root)!;
  ar.container.children.push(field(GH_DISPATCH_MISSING_SOURCE,JSON.stringify({pattern:JSON.stringify([old])})));
  expect(inspectStockDispatch(root)?.missing.has("pattern")).toBe(true);
  archiveEntries(ar.inputs.get("pattern")!).find(p=>archiveLabel(p)==="Source")!.text=now;
  expect(inspectStockDispatch(root)?.missing.has("pattern")).toBe(false);
  const xml=stockDispatchArchiveXml(ar,0,id,[0,0],address,()=>[],new Set());
  expect(xml).not.toContain(old);expect(xml).not.toContain(now);expect(xml).not.toContain(GH_DISPATCH_MISSING_SOURCE);
 });
});

describe("stock Dispatch whole GHX, not ordinary defaults",()=>{
 const point=(x:number,y:number,z:number)=>field("Coordinate",[x,y,z].join(","),"51");
 const cold=(g:ReturnType<typeof parseGhxString>["graph"])=>parseGhxString(exportBlueprintToGhx(g).xml).graph;
 const dispatch=(g:ReturnType<typeof parseGhxString>["graph"])=>g.nodes.find(n=>n.params.gh_stock_dispatch_original)!;
 const positive=(invert:boolean, live=false)=>{
   const root=fixture([mask(),field("InvertBooleans",invert?"True":"False","1"),
      ...(live?[field("SourceCount","1","3"),field("Source",extra,"9",0)]:[])]);
   const p=inspectStockDispatch(root)!;
   const l=p.inputs.get("list")!;
   l.children=archiveEntries(l).filter(x=>!["source","sourcecount"].includes(archiveLabel(x).toLowerCase()));
   l.children.push(persisted(branch("{0}",[point(2,1,-2),point(5,1,-2),point(8,1,-2)])));
   return parseGhxString(`<Archive><chunk name="DefinitionObjects">${xmlChunk(root)}</chunk></Archive>`).graph;
 };
 it("keeps a native point-list and exact edited pattern through two cold round trips",()=>{
   const graph=positive(true),node=dispatch(graph);
   expect(node.kind).toBe("list.dispatch");expect(node.params.pattern).toEqual({kind:"String",value:"1,0"});
   expect(dispatch(cold(cold(positive(false)))).params.pattern).toEqual({kind:"String",value:"0,1"});
   node.params.pattern={kind:"String",value:"false; yes true"};
   node.params.points={kind:"Vec3List",value:[{x:14,y:2,z:5},{x:-1,y:1,z:4}]};
   const edited=dispatch(cold(cold(graph)));
   const ar=readStockDispatchArchive(edited.params.gh_stock_dispatch_original)!;
   expect(edited.kind).toBe("list.dispatch");
   expect(edited.params.pattern).toEqual({kind:"String",value:"0,1,1"});
   expect(edited.params.points).toEqual(node.params.points);
   expect(stockDispatchMask(ar)).toMatchObject({kind:"flat",authored:{value:[true,false,false]},inversion:true});
 });
 it("keeps unresolved live masks and non-stock alias separate",()=>{
   const node=dispatch(cold(cold(positive(true,true))));
   expect(node.kind).toBe("gh.unmapped");
   expect(node.params.pattern).toBeUndefined();
   expect(node.params.gh_stock_dispatch_missing).toBeDefined();
   const alias=fixture([mask()],now);
   alias.children.push(field("Name","Dispatch"));
   const result=parseGhxString(`<Archive><chunk name="DefinitionObjects">${xmlChunk(alias)}</chunk></Archive>`).graph;
   const ordinary=result.nodes.find(n=>n.id===id)!;
   expect(ordinary.kind).toBe("list.dispatch");
   expect(ordinary.params.gh_stock_dispatch_original).toBeUndefined();
 });
});
