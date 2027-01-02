import { describe, expect, it } from "vitest";
import { exportBlueprintToGhx } from "./ghExport";
import { parseGhxString } from "./ghImport";
import { GH_STOCK_BOOLEAN_GUID, STOCK_BOOLEAN_RELAY, readBooleanToggleArchive, readStockBooleanArchive } from "./ghStockBooleanArchive";
import { archiveEntries, archiveLabel } from "./ghListItemArchive";

const id = (n: number) => `318cb0a1-6165-43b6-9c41-${String(n).padStart(12,"0")}`;
const item = (name: string, value: string | number, t = 10, i?: number) =>
  `<item name="${name}" type_code="${t}"${i===undefined?"":` index="${i}"`}>${value}</item>`;
const chunk = (name:string, body:string, i?:number) =>
  `<chunk name="${name}"${i===undefined?"":` index="${i}"`}>${body}</chunk>`;
const obj = (n: number, guid: string, name: string, body = "") => chunk("Object",item("GUID",guid,9)+
  chunk("Container",item("InstanceGuid",id(n),9)+item("Name",name)+body),n);
const branch = (path:string,index:number,values:readonly boolean[]) =>
  chunk("Branch",item("Path",path)+item("Count",values.length,3)+
    values.map((v,i)=>chunk("Item",item("boolean",v?"True":"False",1),i)).join(""),index);
const data = (...branches:string[]) => chunk("PersistentData",item("Count",branches.length,3)+branches.join(""));
const toggle = (n:number,value:boolean) => obj(n,"5a4803c2-5d33-4b27-ad84-bbbe9a93f44d","Boolean Toggle",
  item("Value",value?"True":"False",1));
const relay = (n:number,sources:number[] = [],persisted="",props="",declared=sources.length) =>
  obj(n,GH_STOCK_BOOLEAN_GUID,"Boolean",item("SourceCount",declared,3)+sources.map((v,i)=>item("Source",id(v),9,i)).join("")+props+persisted);
const parse = (body:string) => parseGhxString(`<Archive>${chunk("DefinitionObjects",body)}</Archive>`).graph;
const emit = (g:ReturnType<typeof parse>) => exportBlueprintToGhx(g).xml;
const cold = (g:ReturnType<typeof parse>) => parseGhxString(emit(g)).graph;
const at = (g:ReturnType<typeof parse>,n:number) => g.nodes.find(node=>node.id===id(n))!;
const edge = (from:number,to:number) => ({id:`${from}:${to}`,from_node:id(from),from_pin:"value",to_node:id(to),to_pin:"value"});
const wireEnds = (g:ReturnType<typeof parse>) => g.wires.map(w=>[w.from_node,w.from_pin,w.to_node,w.to_pin]);

describe("stock Grasshopper Boolean parameter", () => {
  it("keeps live Toggle separate, feeds relay chains, and shares one original output across fanout",()=>{
    const g=parse(toggle(1,true)+relay(2,[1],data(branch("{0}",0,[false])),item("Invert","True",1))+
      relay(3,[2])+relay(4,[2])+relay(5,[],data(branch("{0}",0,[false]))));
    expect(at(g,1).kind).toBe("input.bool_toggle");
    expect(at(g,1).params.value).toEqual({kind:"Bool",value:true});
    expect(g.nodes.filter(n=>n.params.gh_stock_boolean_original).map(n=>n.kind)).toEqual(Array(4).fill(STOCK_BOOLEAN_RELAY));
    expect(at(g,2).params.value).toEqual({kind:"Bool",value:false});
    expect(at(g,2).params.invert).toEqual({kind:"Bool",value:true});
    const r=cold(cold(g));
    expect(r.nodes.filter(n=>n.id.startsWith("318cb0a1")).map(n=>n.id)).toEqual(g.nodes.filter(n=>n.id.startsWith("318cb0a1")).map(n=>n.id));
    expect(wireEnds(r)).toEqual(wireEnds(g));
    expect(at(r,2).kind).toBe(STOCK_BOOLEAN_RELAY);
    expect(at(r,2).params.invert).toEqual({kind:"Bool",value:true});
    expect(readStockBooleanArchive(at(r,2).params.gh_stock_boolean_original)?.sources).toEqual([id(1)]);
    expect(emit(r)).toContain(GH_STOCK_BOOLEAN_GUID);
  });

  it("never replaces an absent value with False when disconnecting a live source; restores an actual stored bit",()=>{
    const g=parse(toggle(1,true)+relay(2,[1])+relay(3,[1],data(branch("{0}",0,[false]))));
    g.wires=[];
    const r=cold(cold(g));
    expect(r.wires).toEqual([]);
    expect(at(r,2).kind).toBe("gh.unmapped");
    expect(at(r,2).params.value).toBeUndefined();
    expect(at(r,3).kind).toBe(STOCK_BOOLEAN_RELAY);
    expect(at(r,3).params.value).toEqual({kind:"Bool",value:false});
  });

  it("retains multi-source order, dormant trees/empty branches, and distinguishes missing source from disconnection",()=>{
    const tree=data(branch("{2;4}",0,[true,false]),branch("{3}",1,[]),branch("{7;1}",2,[false]));
    const g=parse(toggle(1,true)+toggle(2,false)+relay(3,[2,1],tree)+relay(4,[99],tree)+
      relay(5,[],data(branch("{0}",0,[true]))));
    expect(at(g,3).kind).toBe("gh.unmapped");
    expect(at(g,4).params.gh_stock_boolean_missing).toBeDefined();
    expect(at(g,3).params.value).toBeUndefined();
    const r=cold(cold(g));
    expect(wireEnds(r)).toEqual(wireEnds(g));
    expect(readStockBooleanArchive(at(r,3).params.gh_stock_boolean_original)?.sources).toEqual([id(2),id(1)]);
    expect(emit(r)).toContain("{2;4}");
    expect(emit(r)).toContain("{3}");
    expect(emit(r)).toContain("{7;1}");
    expect(at(r,4).params.value).toBeUndefined();
    expect(emit(r)).toContain(id(99));
    r.wires.push(edge(5,4));
    const repaired=cold(r);
    expect(at(repaired,4).kind).toBe(STOCK_BOOLEAN_RELAY);
    expect(at(repaired,4).params.value).toBeUndefined();
    expect(emit(repaired)).toContain("{7;1}");
  });

  it("preserves the current Boolean wire into the stock Cull BoolList pattern and keeps Cull inversion separate",()=>{
    const input = (n:number,name:string,sources:number[] = [],props="") => chunk("param_input",
      item("InstanceGuid",id(110+n),9)+item("Name",name)+item("SourceCount",sources.length,3)+
      sources.map((source,i)=>item("Source",id(source),9,i)).join("")+props,n);
    const cull = obj(3,"008e9a6f-478a-4813-8c8a-546273bc3a6b","Cull Pattern",
      input(0,"List")+input(1,"Pattern",[2],item("InvertBooleans","True",1))+
      chunk("param_output",item("InstanceGuid",id(120),9)+item("Name","List"),0));
    const g=parse(toggle(1,true)+relay(2,[1])+cull);
    expect(at(g,2).kind).toBe(STOCK_BOOLEAN_RELAY);
    expect(at(g,3).kind).toBe("list.cull_bool_points");
    expect(at(g,3).params.invert).toEqual({kind:"Bool",value:true});
    expect(at(g,2).params.invert).toBeUndefined();
    expect(wireEnds(g)).toContainEqual([id(2),"value",id(3),"pattern"]);
  });

  it("does not interpret malformed or branched Boolean archives as a scalar",()=>{
    const variants=[
      relay(1,[],data(branch("{3}",0,[false]))),
      relay(2,[],data(branch("{0}",0,[]))),
      relay(3,[],data(branch("{0}",0,[true,false]))),
      relay(4,[],data(chunk("Branch",item("Count",1,3)+chunk("Item",item("boolean","",1),0),0))),
      relay(5,[],data(branch("{0}",0,[true])),item("DataMapping",2,3)),
    ];
    for(const parsed of variants.map(x=>cold(parse(x)))) {
      const parameter = parsed.nodes.find(n=>n.params.gh_stock_boolean_original)!;
      expect(parameter.kind).toBe("gh.unmapped");
      expect(parameter.params.value).toBeUndefined();
    }
  });
});

describe("native Grasshopper ToggleValue", () => {
  const stockGuid = "2e78987b-9dfb-42a2-8b76-3923ac8bd91a";
  const native = (id: number, bit: boolean, extra = "", guid = stockGuid) =>
    obj(id, guid, "Boolean Toggle", item("ToggleValue", bit ? "True" : "False", 1) + extra);
  const container = (g: ReturnType<typeof parse>, n: number) =>
    readBooleanToggleArchive(at(g,n).params.gh_stock_boolean_toggle_original)!.container;
  const records = (g: ReturnType<typeof parse>, n: number) =>
    archiveEntries(container(g,n)).filter(field => ["ToggleValue","Value"].includes(archiveLabel(field)))
      .map(field => [archiveLabel(field),field.attrs.type_code,field.text]);

  it("preserves true and false and feeds existing Boolean Relay fanout through two GHX round trips", () => {
    let g = parse(native(1,true,"",`{${stockGuid.toUpperCase()}}`)+native(2,false)+relay(3,[1])+relay(4,[1])+relay(5,[2]));
    const wires = [[id(1),"value",id(3),"value"],[id(1),"value",id(4),"value"],[id(2),"value",id(5),"value"]];
    for (let i=0; i<3; i++) {
      expect(at(g,1).params.value).toEqual({kind:"Bool",value:true});
      expect(at(g,2).params.value).toEqual({kind:"Bool",value:false});
      expect([3,4,5].map(n=>at(g,n).kind)).toEqual(Array(3).fill(STOCK_BOOLEAN_RELAY));
      expect(wireEnds(g)).toEqual(wires);
      expect(records(g,1)).toEqual([["ToggleValue","1","True"]]);
      expect(records(g,2)).toEqual([["ToggleValue","1","False"]]);
      if (i<2) g=cold(g);
    }
  });

  it("changes only the native slot and removes contradictory legacy aliases", () => {
    const g = parse(native(1,true,item("Value","False",1)+chunk("Toggle",item("Value","False",1)+item("Label","Retained")))
      +native(2,false,item("Value","True",1)));
    expect(at(g,1).params.value).toEqual({kind:"Bool",value:true});
    expect(at(g,2).params.value).toEqual({kind:"Bool",value:false});
    at(g,1).params.value={kind:"Bool",value:false};
    at(g,2).params.value={kind:"Bool",value:true};
    const r=cold(cold(g));
    expect(at(r,1).params.value).toEqual({kind:"Bool",value:false});
    expect(at(r,2).params.value).toEqual({kind:"Bool",value:true});
    expect(records(r,1)).toEqual([["ToggleValue","1","False"]]);
    expect(records(r,2)).toEqual([["ToggleValue","1","True"]]);
    const old = archiveEntries(container(r,1)).find(field=>archiveLabel(field)==="Toggle")!;
    expect(archiveEntries(old).map(field=>[archiveLabel(field),field.text])).toEqual([["Label","Retained"]]);
  });

  it("keeps legacy flat and nested Value layouts when no native slot was present", () => {
    const g=parse(toggle(1,true)+obj(2,stockGuid,"Boolean Toggle",chunk("Toggle",item("Value","False",1))));
    expect(at(g,1).params.value).toEqual({kind:"Bool",value:true});
    expect(at(g,2).params.value).toEqual({kind:"Bool",value:false});
    at(g,1).params.value={kind:"Bool",value:false};
    at(g,2).params.value={kind:"Bool",value:true};
    const r=cold(cold(g));
    expect(records(r,1)).toEqual([["Value","1","False"]]);
    expect(records(r,2)).toEqual([]);
    const nested=archiveEntries(container(r,2)).find(field=>archiveLabel(field)==="Toggle")!;
    expect(archiveEntries(nested).map(field=>[archiveLabel(field),field.attrs.type_code,field.text]))
      .toEqual([["Value","1","True"]]);
    expect(at(r,2).params.value).toEqual({kind:"Bool",value:true});
  });
});
