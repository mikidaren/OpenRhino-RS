import { describe, expect, it } from "vitest";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";

const merge = "3cadddef-1e2b-4c09-9390-0e8f78f7609f";
const entwine = "c9785b8e-2f30-4f90-8ee3-cca710f82402";
const id = (n: number) => `19389256-ab70-41b2-9321-${String(n).padStart(12,"0")}`;
const item = (name:string, value:string|number, type=10, index?:number) =>
  `<item name="${name}" type_code="${type}"${index===undefined?"":` index="${index}"`}>${value}</item>`;
const chunk = (name:string, body:string, index?:number) =>
  `<chunk name="${name}"${index===undefined?"":` index="${index}"`}>${body}</chunk>`;
const stream = (name:string,guid:string,n:number,ports:string,flatten="") =>
  chunk("Object", item("GUID",guid,9)+item("Name",name)+chunk("Container",
    item("InstanceGuid",id(n),9)+item("Name",name)+item("NickName",name)+flatten+chunk("ParameterData",ports)));
const port = (d:string,idx:number,n:number,name:string,...src:number[]) =>
  chunk(d,item("InstanceGuid",id(n),9)+item("Name",name)+item("NickName",name)+item("SourceCount",src.length,3)+
    src.map((s,i)=>item("Source",id(s),9,i)).reverse().join(""),idx);
const definition = (nodes:string) => `<Archive>${chunk("Definition",chunk("DefinitionObjects",nodes))}</Archive>`;
const fixture = (flag:string) => definition(
  stream("Merge",merge,1,item("InputCount",3,3)+
    port("InputParam",0,101,"Data 1")+port("InputParam",1,102,"Data 2")+port("InputParam",2,103,"Data 3")+
    port("OutputParam",0,104,"Result"))+
  stream("Merge",merge,2,port("InputParam",0,201,"Input")+port("OutputParam",0,204,"Result"))+
  stream("Entwine",entwine,3,item("InputCount",2,3)+
    port("InputParam",0,301,"Branch {2;4}",104,204)+port("InputParam",1,302,"Branch {9;1}",204)+
    port("OutputParam",0,304,"Result"),item("FlattenInputs",flag,1)));

describe("opaque stock Merge and Entwine GHX stream archive", () => {
  it.each(["True","False"])("keeps stock GUID, inputs, paths and source order with Flatten Inputs %s", flag => {
    const parsed=parseGhxString(fixture(flag));
    const consuming=parsed.graph.nodes.find(n=>n.label==="Entwine")!;
    expect(consuming.kind).toBe("gh.unmapped");
    expect(parsed.graph.wires.filter(w=>w.to_node===consuming.id && w.to_pin==="branch_2_4").map(w=>w.from_node))
      .toEqual([id(1),id(2)]);
    const exported=exportBlueprintToGhx(parsed.graph).xml;
    expect(exported).toContain(merge);
    expect(exported).toContain(entwine);
    expect(exported).toContain("Data 3");
    const cold=parseGhxString(exported).graph;
    const targets=cold.nodes.filter(n=>n.label==="Merge");
    expect(targets).toHaveLength(2);
    const ent=cold.nodes.find(n=>n.label==="Entwine")!;
    expect(ent.kind).toBe("gh.unmapped");
    expect(ent.params.flatten_inputs).toEqual({kind:"Bool",value:flag==="True"});
    expect(cold.wires.filter(w=>w.to_node===ent.id).map(w=>[targets.findIndex(n=>n.id===w.from_node),w.from_pin,w.to_pin]))
      .toEqual([[0,"result","branch_2_4"],[1,"result","branch_2_4"],[1,"result","branch_9_1"]]);
  });

  it("exports edited inputs, not stale original archive links", () => {
    const {graph}=parseGhxString(fixture("False"));
    graph.wires=graph.wires.filter(w=>!(w.from_node===id(1) && w.to_pin==="branch_2_4"));
    const cold=parseGhxString(exportBlueprintToGhx(graph).xml).graph;
    const ent=cold.nodes.find(n=>n.label==="Entwine")!;
    expect(cold.wires.filter(w=>w.to_node===ent.id).map(w=>w.to_pin)).toEqual(["branch_2_4","branch_9_1"]);
  });
});
