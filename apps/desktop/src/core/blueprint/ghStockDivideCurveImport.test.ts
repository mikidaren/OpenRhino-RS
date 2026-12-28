import { expect, it } from "vitest";
import { parseGhxString } from "./ghImport";

const stock = "2162e72e-72fc-4bf8-9459-d4d82fa8aa14";
const panel = "59e0b89a-e487-49f8-bab8-b5bab16be14c";
const id = (n: number) => `65e4df57-61ae-485d-92aa-${String(n).padStart(12,"0")}`;
const item = (name: string, text: string | number) => `<item name="${name}">${text}</item>`;
const obj = (n: number, guid: string, name: string, contents: string) =>
  `<chunk name="Object">${item("GUID",guid)}<chunk name="Container">${item("Name",name)}${item("InstanceGuid",id(n))}${contents}</chunk></chunk>`;
const port = (dir: "input"|"output", n: number, name: string, nick: string, data="") =>
  `<chunk name="param_${dir}">${item("InstanceGuid",id(n))}${item("Name",name)}${item("NickName",nick)}${data}</chunk>`;
const datum = (name: string, value: string | number) => `<chunk name="Item">${item(name,value)}</chunk>`;
const tree = (items: string, count=1) =>
  `<chunk name="PersistentData">${item("Count",1)}<chunk name="Branch">${item("Path","{0}")}${item("Count",count)}${items}</chunk></chunk>`;
const divide = (guid=stock, count=tree(datum("number",10)), kinks=tree(datum("boolean","False"))) =>
  obj(2,guid,"Divide Curve",port("input",21,"Curve","C")+port("input",22,"Count","N",count)+
    port("input",23,"Kinks","K",kinks)+port("output",24,"Points","P")+
    port("output",25,"Tangents","T")+port("output",26,"Parameters","t"));
const load = (nodes: string) => parseGhxString(`<Archive><chunk name="DefinitionObjects">${nodes}</chunk></Archive>`);

it("sets segment mode only for the authentic stock class and retains real N and stored Kinks", () => {
  const r=load(divide());
  expect(r.graph.nodes.find(n=>n.id===id(2))).toMatchObject({
    kind:"list.curve_divide",
    params:{count:{kind:"Int",value:10},count_is_segments:{kind:"Bool",value:true},gh_divide_kinks:{kind:"Bool",value:false}},
  });
  const replacement=load(divide(id(999)));
  expect(replacement.graph.nodes.find(n=>n.id===id(2))?.params.count_is_segments).toBeUndefined();
});

it("keeps a real positive integral count source rather than detaching it onto stored N=10", () => {
  const input=obj(1,panel,"Panel",item("UserText",20));
  const r=load(input+divide(stock,item("Source",id(1))+tree(datum("number",10))));
  expect(r.graph.nodes.find(n=>n.id===id(1))).toMatchObject({kind:"input.float_literal",params:{value:{kind:"Float",value:20}}});
  expect(r.graph.wires).toEqual([expect.objectContaining({from_node:id(1),from_pin:"value",to_node:id(2),to_pin:"count"})]);
});

it("preserves P, T, and t separately and does not map genuine curve parameters onto normalized TOMO fractions", () => {
  const displays=[24,25,26].map((n,i)=>obj(3+i,panel,"Panel",item("Source",id(n)))).join("");
  const r=load(divide()+displays);
  expect(r.graph.wires.map(w=>w.from_pin)).toEqual(["points","gh_divide_tangents","gh_divide_parameters"]);
  expect(r.warnings.filter(w=>w.includes("exact tangent and curve-parameter"))).toHaveLength(2);
});

it("preserves an unconnected multi-value N without substituting the count default", () => {
  const r=load(divide(stock,tree(datum("number",7)+datum("number",11),2)));
  expect(r.graph.nodes.find(n=>n.id===id(2))).toMatchObject({kind:"gh.unmapped",params:{
    gh_divide_count_persistent:{kind:"String",value:expect.stringContaining('"11"')},
  }});
});
