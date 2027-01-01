import type { PinValue } from "../../types/blueprint";
import { describe, it, expect } from "vitest";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";
import { GH_NEGATIVE_GUID } from "./ghStockNegative";

const id = (n: number) => `33b7a48d-f705-42b3-b64e-${String(n).padStart(12,"0")}`;
const item = (name: string, value: string | number, t = 10, i?: number) =>
  `<item name="${name}" type_code="${t}"${i === undefined ? "" : ` index="${i}"`}>${value}</item>`;
const chunk = (name: string, body: string, i?: number) =>
  `<chunk name="${name}"${i === undefined ? "" : ` index="${i}"`}>${body}</chunk>`;
const object = (n: number, guid: string, body: string) => chunk("Object", item("GUID",guid,9) +
  chunk("Container",item("InstanceGuid",id(n),9)+body),n);
const branch = (path: string, i: number, values: number[]) => chunk("Branch",
  item("Path",path)+item("Count",values.length,3)+values.map((x,j) => chunk("Item",item("number",x,6),j)).join(""),i);
const data = (values: number[]) => chunk("PersistentData",item("Count",1,3)+branch("{0}",0,values));
const tree = chunk("PersistentData",item("Count",3,3)+branch("{2;4}",0,[-2,0])+branch("{3}",1,[])+branch("{7;1}",2,[4,4]));
const negative = (n: number, sources: number[] = [], persisted = "", props = "") => object(n,GH_NEGATIVE_GUID,
  item("Name","Negative")+item("NickName","Neg") +
  chunk("param_input",item("InstanceGuid",id(n+100),9)+item("Name","Value")+item("NickName","x")+
    item("SourceCount",sources.length,3)+sources.map((v,i)=>item("Source",id(v),9,i)).join("")+props+persisted,0) +
  chunk("param_output",item("InstanceGuid",id(n+200),9)+item("Name","Result")+item("NickName","y"),0));
const number = (n: number, persistent: string, asTree = false) => object(n,"3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312",
  item("Name","Number")+(asTree ? item("TOMO3D_NumberTree","1") : "")+persistent);
const parse = (body: string) => parseGhxString(`<Archive>${chunk("DefinitionObjects",body)}</Archive>`).graph;
const xml = (graph: ReturnType<typeof parse>) => exportBlueprintToGhx(graph).xml;
const cold = (graph: ReturnType<typeof parse>) => parseGhxString(xml(graph)).graph;
const archived = (graph: ReturnType<typeof parse>) => graph.nodes.filter(n => n.params.gh_stock_negative_original);
const value = (pin: PinValue | undefined) => pin && "value" in pin ? pin.value : undefined;
const at = (g: ReturnType<typeof parse>, n: number) => g.nodes.find(node=>node.id===id(n))!;

describe("stock Negative", () => {
  it("preserves signed, zero and live scalar values and a single output's two fanouts", () => {
    const g = parse(number(1,data([14.4]))+negative(2,[1])+negative(3,[202])+negative(4,[202])+negative(5,[],data([-3]))+negative(6,[],data([0])));
    expect(archived(g).map(n=>n.kind)).toEqual(Array(5).fill("math.mul"));
    expect(value(at(g,1).params.value)).toBe(14.4);
    expect(value(at(g,5).params.a)).toBe(-3);
    expect(value(at(g,6).params.a)).toBe(0);
    at(g,1).params.value = {kind:"Float",value:4.5};
    at(g,5).params.a = {kind:"Float",value:-8.25};
    const r = cold(cold(g));
    expect(value(r.nodes.find(n=>n.kind==="input.float_literal")?.params.value)).toBe(4.5);
    expect(archived(r).map(n=>n.kind)).toEqual(Array(5).fill("math.mul"));
    expect(archived(r).filter(n=>n.params.a).map(n=>value(n.params.a))).toEqual([-8.25,0]);
    const shared = r.wires.filter(w=>w.from_node===archived(r)[0].id);
    expect(shared.map(w=>[w.from_pin,w.to_pin])).toEqual([["result","a"],["result","a"]]);
    expect(xml(r)).toContain(GH_NEGATIVE_GUID);
  });

  it("exports actual Multiply after a b edit or connection, never a false stock Negative", () => {
    const g = parse(negative(2,[],data([2])) + negative(3,[],data([-3])) + negative(4,[],data([7])));
    at(g,2).params.b = {kind:"Float",value:3};
    g.wires.push({id:"b",from_node:id(4),from_pin:"result",to_node:id(3),to_pin:"b"});
    const once = cold(g), r = cold(once);
    expect(archived(r)).toHaveLength(1);
    const products = r.nodes.filter(n=>n.kind==="math.mul");
    expect(products).toHaveLength(3);
    expect(products.map(n=>value(n.params.b))).toEqual([3,-1,-1]);
    const edge=r.wires[0];
    expect(edge.to_pin).toBe("b");
    expect(edge.from_node).toBe(archived(r)[0].id);
  });

  it("roundtrips a typed tree and dormant scalar with no silent substitution, and recovers on a new scalar wire", () => {
    const g = parse(number(1,tree,true)+negative(2,[1],data([9]))+negative(3,[],data([4])));
    expect(at(g,2).kind).toBe("gh.unmapped");
    const r = cold(cold(g)), source = r.nodes.find(n=>n.kind==="input.float_tree")!, [opaque, scalar] = archived(r);
    expect(opaque.kind).toBe("gh.unmapped");
    expect(opaque.params.a).toBeUndefined();
    expect(value(opaque.params.gh_stock_negative_original)).toContain("PersistentData");
    expect(value(source.params.values)).toEqual([{path:[2,4],items:[-2,0]},{path:[3],items:[]},{path:[7,1],items:[4,4]}]);
    expect(r.wires.map(w=>[w.from_node,w.from_pin,w.to_node,w.to_pin])).toEqual([[source.id,"values",opaque.id,"a"]]);
    r.wires = [{id:"repaired",from_node:scalar.id,from_pin:"result",to_node:opaque.id,to_pin:"a"}];
    const repaired = cold(r);
    expect(archived(repaired).every(n=>n.kind==="math.mul")).toBe(true);
    expect(repaired.wires).toHaveLength(1);
  });

  it("preserves all live multiple inputs, never resurrects a removed wire, and leaves a missing reference opaque", () => {
    const g = parse(negative(1,[],data([5]))+negative(2,[],data([6]))+
      negative(3,[201,202],data([9]))+negative(4,[999],data([10]))+negative(5,[201,999],data([11])));
    const r = cold(cold(g)), [first,,multi,missing,partial] = archived(r);
    expect([multi,missing,partial].map(n=>n.kind)).toEqual(Array(3).fill("gh.unmapped"));
    expect(r.wires.filter(w=>w.to_node===multi.id)).toHaveLength(2);
    expect(r.wires.filter(w=>w.to_node===partial.id)).toHaveLength(1);
    r.wires = r.wires.filter(w=>w.to_node!==multi.id||w.from_node===first.id);
    r.wires.push({id:"new",from_node:first.id,from_pin:"result",to_node:missing.id,to_pin:"a"});
    const repaired = cold(cold(r));
    expect(archived(repaired).slice(2).map(n=>n.kind)).toEqual(["math.mul","math.mul","gh.unmapped"]);
    expect(repaired.wires).toHaveLength(3);
  });

  it("keeps typed grafted or multiple dormant values as authored and doesn't turn no input into zero", () => {
    const r = cold(cold(parse(negative(2,[],data([8]),item("Mapping",2,3))+
      negative(3,[],data([2,3]))+negative(4))));
    expect(archived(r).map(n=>n.kind)).toEqual(Array(3).fill("gh.unmapped"));
    expect(value(archived(r)[0].params.gh_stock_negative_original)).toContain("Mapping");
    expect(value(archived(r)[1].params.gh_stock_negative_original)).toContain("PersistentData");
    expect(archived(r)[2].params.a).toBeUndefined();
  });
});
