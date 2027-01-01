import { expect, it } from "vitest";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import { deserializeTomo3DProject } from "../projectIO";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";
import { GH_REMAP_GUID, STOCK_REMAP_EXPORT, foldStockScalarRemaps } from "./ghStockScalarRemap";

const ids=(i:number)=>"181192a6-49d2-42aa-ad38-"+String(i).padStart(12,"0");
const item=(n:string,v:string|number,t:number=10)=>`<item name="${n}" type_code="${t}">${v}</item>`;
const port=(p:"input"|"output",i:number,n:string,k:string,c:number,source?:number,value="") => `<chunk name="param_${p}" index="${i}">${item("Name",n)}${item("NickName",k)}${item("InstanceGuid",ids(c),9)}${source===undefined?"":item("Source",ids(source),9)}${value ? `<chunk name="PersistentData">${item("Count",1,3)}<chunk name="Branch" index="0">${item("Count",1,3)}${item("Path","{0}")}<chunk name="Item" index="0">${value}</chunk></chunk></chunk>`:""}</chunk>`;
const iv=(a:number,b:number)=>`<item name="Interval" type_code="60" type_name="gh_interval1d"><A>${a}</A><B>${b}</B></item>`;
const value=(n:number)=>item("number",n,6);
const obj=(n:string,g:string,id:number,c:string)=>`<chunk name="Object">${item("GUID",g,9)}${item("Name",n)}<chunk name="Container">${item("InstanceGuid",ids(id),9)}${item("Name",n)}${c}</chunk></chunk>`;
const domain=(id:number,a:number,b:number)=>obj("Construct Domain","d1a28e95-cf96-4936-bf34-8bf142d731bf",id,
 port("input",0,"Start","A",id*10+1,undefined,value(a))+port("input",1,"End","B",id*10+2,undefined,value(b))+port("output",0,"Domain","I",id*10+3));
const sphere=(id:number,source:number)=>obj("Sphere","dabc854d-f50e-408a-b001-d043c7de151d",id,
 port("input",1,"Radius","R",id*10+1,source)+port("output",0,"Sphere","S",id*10+2));
const remap=(wired:boolean,n:number)=>obj("Remap Numbers","2fcc2743-8339-4cdf-a046-a1f17439191d",4,
 port("input",0,"Value","V",41,undefined,value(n))+port("input",1,"Source","S",42,wired?13:undefined,iv(10,20))+
 port("input",2,"Target","T",43,wired?23:undefined,iv(70,30))+
 port("output",0,"Mapped","R",44)+port("output",1,"Clipped","C",45));
const xml=(tail:string)=>`<Archive><chunk name="DefinitionObjects">${tail}</chunk></Archive>`;

it("keeps literal source and reversed target; R and C stay independent and archive faithfully",()=>{
  const imported=parseGhxString(xml(remap(false,25)+sphere(5,44)+sphere(6,45))).graph;
  const r=imported.nodes.find(n=>n.id===ids(4))!;
  expect(r.kind).toBe("math.remap");
  expect(r.params.in_min).toEqual({kind:"Float",value:10});
  expect(r.params.out_min).toEqual({kind:"Float",value:70});
  expect(r.params.out_max).toEqual({kind:"Float",value:30});
  const c=imported.nodes.find(n=>n.kind==="math.clamp")!;
  expect(imported.wires).toEqual(expect.arrayContaining([
    expect.objectContaining({from_node:r.id,to_node:ids(5),to_pin:"radius"}),
    expect.objectContaining({from_node:c.id,to_node:ids(6),to_pin:"radius"}),
  ]));
  const saved=deserializeTomo3DProject(serializeStandaloneBlueprint(imported,[]));
  if(!saved.ok) throw new Error(saved.error);
  const ghx=exportBlueprintToGhx(saved.project.blueprint).xml;
  expect(ghx).toContain(GH_REMAP_GUID);
  expect(ghx).toContain("<A>70</A><B>30</B>");
  expect(ghx).not.toContain("TOMO3D math.clamp");
  const reopened=parseGhxString(ghx).graph;
  const spheres=reopened.nodes.filter(n=>n.kind==="solid.sphere");
  const incoming=spheres.map(n=>reopened.wires.find(w=>w.to_node===n.id&&w.to_pin==="radius")?.from_node);
  expect(incoming.map(id=>reopened.nodes.find(n=>n.id===id)?.kind)).toEqual(["math.remap","math.clamp"]);
});

it("typed live source and target remain directed intervals and do not multiply helper nodes",()=>{
  const parsed=parseGhxString(xml(domain(1,20,10)+domain(2,70,30)+remap(true,25)+sphere(5,44)+sphere(6,45))).graph;
  const c=parsed.nodes.find(n=>n.kind==="math.clamp")!;
  expect(parsed.wires.filter(w=>w.to_node===c.id).map(w=>w.to_pin).sort()).toEqual(["max","min","value"]);
  const exportPlan=foldStockScalarRemaps(parsed);
  expect(exportPlan.nodes.find(n=>n.kind===STOCK_REMAP_EXPORT)?.params.source_domain).toEqual({kind:"Interval",value:{start:10,end:20}});
  expect(exportPlan.wires).toEqual(expect.arrayContaining([
    expect.objectContaining({from_node:ids(1),from_pin:"domain",to_pin:"source_domain"}),
    expect.objectContaining({from_node:ids(2),from_pin:"domain",to_pin:"target_domain"}),
    expect.objectContaining({from_node:ids(4),from_pin:"result",to_node:ids(5)}),
    expect.objectContaining({from_node:ids(4),from_pin:"clipped",to_node:ids(6)}),
  ]));
  const exported=exportBlueprintToGhx(parsed).xml;
  expect(exported.match(new RegExp(GH_REMAP_GUID,"g"))).toHaveLength(1);
  expect(exported).not.toContain("Deconstruct Domain");
  const re= parseGhxString(exported).graph;
  expect(re.nodes.filter(n=>n.kind==="math.deconstruct_domain")).toHaveLength(2);
  expect(re.nodes.filter(n=>n.kind==="math.clamp")).toHaveLength(1);
  const after=foldStockScalarRemaps(re);
  expect(after.wires.filter(w=>w.to_pin==="source_domain"||w.to_pin==="target_domain")).toHaveLength(2);
  expect(after.wires.filter(w=>w.to_pin==="radius").map(w=>w.from_pin).sort()).toEqual(["clipped","result"]);
});

it("does not fold a helper with additional consumers or changed clip parameters",()=>{
  const parsed=parseGhxString(xml(domain(1,20,10)+domain(2,70,30)+remap(true,25)+sphere(5,44))).graph;
  const helper=parsed.nodes.find(n=>n.kind==="math.deconstruct_domain")!;
  const shared={id:"authored-share",from_node:helper.id,from_pin:"start",to_node:ids(5),to_pin:"radius"};
  const graph={...parsed,wires:[...parsed.wires,shared]};
  expect(foldStockScalarRemaps(graph)).toBe(graph);
  expect(graph.wires).toContain(shared);
  const literal=parseGhxString(xml(remap(false,25)+sphere(5,45))).graph;
  const clip=literal.nodes.find(n=>n.kind==="math.clamp")!;
  clip.params.min={kind:"Float",value:44};
  expect(foldStockScalarRemaps(literal)).toBe(literal);
});

it("does not rewrite or re-identify ordinary authored TOMO math.remap",()=>{
  const stock=parseGhxString(xml(remap(false,25)+sphere(5,44))).graph;
  const old={...stock, nodes:stock.nodes.map(n=>n.id===ids(4)?{...n,params:{
    value:{kind:"Float" as const,value:5},in_min:{kind:"Float" as const,value:0},
    in_max:{kind:"Float" as const,value:10},out_min:{kind:"Float" as const,value:4},out_max:{kind:"Float" as const,value:8},
  }}:n)};
  expect(foldStockScalarRemaps(old)).toBe(old);
  expect(exportBlueprintToGhx(old).xml).not.toContain(GH_REMAP_GUID);
});

it("never substitutes a dormant interval for an explicitly connected unsupported domain source", () => {
  const unsupported=obj("Bounds","f44b92b0-3b5b-493a-86f4-fd7408c3daf3",1,
    port("output",0,"Domain","I",13));
  const graph=parseGhxString(xml(unsupported+domain(2,70,30)+remap(true,15)+sphere(5,44))).graph;
  const archived=graph.nodes.find(n=>n.id===ids(4))!;
  expect(archived.kind).toBe("gh.unmapped");
  expect(archived.params.gh_stock_remap_original?.kind).toBe("String");
  expect(graph.wires.some(w=>w.from_node===ids(1)&&w.to_node===archived.id)).toBe(true);
  expect(graph.nodes.some(n=>n.kind==="math.clamp")).toBe(false);
});

it("composes stock trig Result → V and C → stock trig radians, preserving both provenance folds",()=>{
  const cos="d2d2a900-780c-4d58-9a35-1f9d8d35df6f";
  const before=obj("Cosine",cos,7,port("input",0,"Value","x",71,undefined,value(Math.PI/3))+
    port("output",0,"Result","y",72));
  const stock=remap(false,0)
    .replace(port("input",0,"Value","V",41,undefined,value(0)),port("input",0,"Value","V",41,72,value(0)))
    .replace(iv(10,20),iv(0,1));
  const after=obj("Cosine",cos,8,port("input",0,"Value","x",81,45)+port("output",0,"Result","y",82));
  let g=parseGhxString(xml(before+stock+sphere(5,44)+after+sphere(6,82))).graph;
  for(let iteration=0;iteration<2;iteration++){
    const r=g.nodes.find(n=>n.kind==="math.remap")!;
    const c=g.nodes.find(n=>n.kind==="math.clamp")!;
    const input=g.wires.find(w=>w.to_node===r.id&&w.to_pin==="value")!;
    expect(input.from_pin).toBe("cos");
    expect(g.nodes.find(n=>n.id===input.from_node)?.params.gh_trig_output).toEqual({kind:"String",value:"cos"});
    const radianAdapter=g.wires.find(w=>w.from_node===c.id&&w.to_pin==="a")!;
    expect(g.nodes.find(n=>n.id===radianAdapter.to_node)?.params.b).toEqual({kind:"Float",value:180/Math.PI});
    const exported=exportBlueprintToGhx(g).xml;
    expect(exported.match(new RegExp(GH_REMAP_GUID,"g"))).toHaveLength(1);
    expect(exported.match(new RegExp(cos,"g"))).toHaveLength(2);
    g=parseGhxString(exported).graph;
  }
});
