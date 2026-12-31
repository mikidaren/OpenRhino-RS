import {expect,it} from "vitest";
import {parseGhxString} from "./ghImport";
import {parseBlueprintBoolList} from "./literalDraft";
import {buildCatalog} from "./catalog";

const cull="008e9a6f-478a-4813-8c8a-546273bc3a6b";
const panel="59e0b89a-e487-49f8-bab8-b5bab16be14c";
const id=(n:number)=>`dec9023e-608d-4c24-96fc-${String(n).padStart(12,"0")}`;
const item=(name:string,text:string|number,att="")=>`<item name="${name}" ${att}>${text}</item>`;
const object=(n:number,kind:string,name:string,body:string)=>`<chunk name="Object">
  ${item("GUID",kind)}<chunk name="Container">${item("Name",name)}${item("InstanceGuid",id(n))}${body}</chunk></chunk>`;
const p=(dir:"input"|"output",n:number,name:string,nick:string,body="")=>`<chunk name="param_${dir}">
  ${item("InstanceGuid",id(n))}${item("Name",name)}${item("NickName",nick)}${body}</chunk>`;
const tree=(bits:boolean[])=>`<chunk name="PersistentData">${item("Count",1)}<chunk name="Branch">${item("Path","{0}")}
  ${item("Count",bits.length)}${bits.map((b,i)=>`<chunk name="Item" index="${i}">${item("boolean",b?"True":"False",'type_code="1"')}</chunk>`).join("")}</chunk></chunk>`;
const source=(text:string,multi=false)=>object(1,panel,"Panel",
  item("UserText",text)+item("Multiline",multi?"True":"False"));
const list=(n:number, invert=false, field=item("Source",id(1)), kind=cull, extra="")=>
  object(n,kind,"Cull Pattern",p("input",n*10+1,"List","L")+p("input",n*10+2,"Cull Pattern","P",
    field+tree([false,false,true,true])+(invert?item("InvertBooleans","True"):"")+extra)+p("output",n*10+3,"List","L"));
const parse=(body:string)=>parseGhxString(`<Archive><chunk name="DefinitionObjects">${body}</chunk></Archive>`);
const at=(result:ReturnType<typeof parse>, n:number)=>result.graph.nodes.find(x=>x.id===id(n));

it("promotes one genuine shared ordered Boolean Panel, with each target keeping its own mask and inversion",()=>{
 const text="1\r\n1\r\n0\r\n0";
 const r=parse(source(text)+list(2)+list(3,true));
 expect(at(r,1)).toMatchObject({kind:"input.bool_list",params:{
   user_text:{kind:"String",value:text},values:{kind:"BoolList",value:[true,true,false,false]},
 }});
 for(const n of [2,3]) {
   expect(at(r,n)).toMatchObject({kind:"list.cull_bool_points",params:{
    pattern:{kind:"BoolList",value:[false,false,true,true]},
    gh_cull_pattern_persistent:{kind:"String",value:expect.stringContaining("boolean")},
   }});
   expect(r.graph.wires).toContainEqual(expect.objectContaining({from_node:id(1),from_pin:"values",to_node:id(n),to_pin:"pattern"}));
 }
 expect(at(r,2)?.params.invert).toBeUndefined();
 expect(at(r,3)?.params.invert).toEqual({kind:"Bool",value:true});
});

it.each([["True\r\n\r\nFalse",false],["True\r\nFalse\r\n",false],["True\r\nFalse",true],["True\n?\nFalse",false]] as const)
 ("does not manufacture Boolean rows for malformed or single-string source %j", (value,multi)=>{
 const r=parse(source(value,multi)+list(2));
 expect(at(r,1)).toMatchObject({kind:"gh.unmapped",params:{user_text:{kind:"String",value}}});
 expect(r.graph.wires).toContainEqual(expect.objectContaining({from_node:id(1),from_pin:"panel",to_node:id(2),to_pin:"pattern"}));
});

it("does not globally reinterpret a shared text source for unrelated consumers",()=>{
 const readout=object(4,panel,"Panel",item("Source",id(1)));
 const r=parse(source("False\nTrue")+list(2)+readout);
 expect(at(r,1)?.kind).toBe("gh.unmapped");
 expect(r.graph.wires).toHaveLength(2);
});

it("retains original transformed branch data without claiming its result",()=>{
 const r=parse(source("False\nTrue")+list(2,false,item("Source",id(1)),cull,item("Graft","True")));
 expect(at(r,2)).toMatchObject({kind:"gh.unmapped",params:{gh_cull_pattern_persistent:{kind:"String", value:expect.stringContaining("boolean")}}});
 expect(r.graph.wires).toHaveLength(1);
});

it("keeps the legacy string node untouched and the new Boolean source editable without compacting missing items",()=>{
 const specs=buildCatalog();
 expect(specs.find(s=>s.kind==="list.cull_pattern")?.inputs.find(x=>x.id==="pattern")?.pin_type).toBe("String");
 expect(specs.find(s=>s.kind==="list.cull_bool_points")?.inputs.find(x=>x.id==="pattern")?.pin_type).toBe("BoolList");
 expect(parseBlueprintBoolList("true, false\n1 0")).toEqual([true,false,true,false]);
 expect(parseBlueprintBoolList("true\n\nfalse")).toBeNull();
 expect(parseBlueprintBoolList("")).toEqual([]);
});

it.each([
  ["false\ntrue",false,[false,true]],["FALSE\rTRUE",false,[false,true]],
  ["1\r\n0\r\n1",false,[true,false,true]],[" false ",true,[false]],
  ["True",true,[true]],["1",false,[true]],["0",false,[false]],
  ["False\nFalse\nTrue",false,[false,false,true]],
  [" 1\r\n  0  \r\n 1 ",false,[true,false,true]],
  ["true\rfalse\ntrue",false,[true,false,true]],
] as const)("keeps the complete authored %j Boolean sequence", (text,multi,expected)=>{
  const r=parse(source(text,multi)+list(2));
  expect(at(r,1)).toMatchObject({kind:"input.bool_list",params:{
    user_text:{kind:"String",value:text},values:{kind:"BoolList",value:expected},
  }});
  expect(r.graph.wires).toContainEqual(expect.objectContaining({from_node:id(1),from_pin:"values",to_node:id(2),to_pin:"pattern"}));
});

it("uses the originally stored ordered Boolean mask when P is truly disconnected",()=>{
  const r=parse(list(2,true,""));
  expect(r.graph.wires).toHaveLength(0);
  expect(at(r,2)).toMatchObject({kind:"list.cull_bool_points",params:{
    pattern:{kind:"BoolList",value:[false,false,true,true]},invert:{kind:"Bool",value:true},
  }});
});

it.each(["true; false","1  0","TRUE\r\nFALSE"," true \n false "])(
  "lets an authored Boolean List use ordinary typed syntax %j", text=>{
    expect(parseBlueprintBoolList(text)).toEqual([true,false]);
  },
);

const archiveWire = (from:number,to:number,output=0,input=1) =>
  `<Wire Source="${id(from)}" Target="${id(to)}" SourceIndex="${output}" TargetIndex="${input}"/>`;
const cullPatternWires = (r:ReturnType<typeof parse>) =>
  r.graph.wires.filter(w=>w.to_node===id(2)&&w.to_pin==="pattern");

it.each([2,22])("coalesces the same Cull edge across inline Source and archive Wire with target %i", to=>{
  const r=parse(source("False\nTrue")+list(2,false,item("Source",id(1))+item("SourceCount",1))+archiveWire(1,to));
  expect(at(r,2)?.kind).toBe("list.cull_bool_points");
  expect(at(r,1)?.kind).toBe("input.bool_list");
  expect(cullPatternWires(r)).toEqual([
    expect.objectContaining({from_node:id(1),from_pin:"values",to_node:id(2),to_pin:"pattern"}),
  ]);
  expect(at(r,2)?.params.gh_cull_original).toMatchObject({
    kind:"String",value:expect.stringContaining(id(to)),
  });
});

it("does not conflate a second real source with a redundant wire representation", ()=>{
  const other=object(4,panel,"Panel",item("UserText","True\nFalse")+item("Multiline","False"));
  const r=parse(source("False\nTrue")+other+list(2,false,item("Source",id(1))+item("SourceCount",1))+archiveWire(4,22));
  expect(at(r,2)?.kind).toBe("gh.unmapped");
  expect(r.graph.wires.filter(w=>w.to_node===id(2)).map(w=>w.from_node).sort()).toEqual([id(1),id(4)]);
  expect(at(r,2)?.params.pattern?.kind).not.toBe("BoolList");
});

it.each([
  archiveWire(1,22)+archiveWire(1,22),
  archiveWire(1,22,0,0),
])("leaves repeated same-format or contradictory-slot records archive-only", records=>{
  const r=parse(source("False\nTrue")+list(2,false,item("Source",id(1))+item("SourceCount",1))+records);
  expect(at(r,2)?.kind).toBe("gh.unmapped");
});
