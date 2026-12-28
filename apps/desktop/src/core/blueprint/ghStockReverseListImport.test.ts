import { expect, it } from "vitest";
import { parseGhxString } from "./ghImport";

const reverseGuid = "6ec97ea8-c559-47a2-8d0f-ce80c794d1f4";
const panelGuid = "59e0b89a-e487-49f8-bab8-b5bab16be14c";
const id = (n: number) => `65e4df57-61ae-485d-92aa-${n.toString().padStart(12,"0")}`;
const item = (name: string, text: string | number, attrib = "") => `<item name="${name}" ${attrib}>${text}</item>`;
const obj = (n: number, guid: string, name: string, contents: string) =>
  `<chunk name="Object">${item("GUID",guid)}<chunk name="Container">${item("Name",name)}${item("InstanceGuid",id(n))}${contents}</chunk></chunk>`;
const panel = (n: number, text: string, multiline: boolean) => obj(n,panelGuid,"Panel",item("UserText",text)+item("Multiline",multiline ? "True" : "False"));
const port = (dir: "input"|"output", n: number, extra="") =>
  `<chunk name="param_${dir}">${item("InstanceGuid",id(n))}${item("Name","List")}${item("NickName","L")}${extra}</chunk>`;
const reverse = (contents=item("Source",id(1)), guid=reverseGuid) =>
  obj(2,guid,"Reverse List",port("input",21,contents)+port("output",22));
const display = obj(3,panelGuid,"Panel",item("Source",id(22)));
const load = (nodes: string) => parseGhxString(`<Archive><chunk name="DefinitionObjects">${nodes}</chunk></Archive>`);
const graphNode = (r: ReturnType<typeof load>, n: number) => r.graph.nodes.find(v => v.id===id(n));
const wires = (r: ReturnType<typeof load>) => r.graph.wires.map(w => [w.from_node,w.from_pin,w.to_node,w.to_pin]);

it("maps the genuine numeric L-to-L Reverse, preserving every explicit Panel number and both wires", () => {
  const authored = "0\r\n10\r\n20\r\n30\r\n40\r\n50";
  const r = load(panel(1,authored,false)+reverse()+display);
  expect(graphNode(r,1)).toMatchObject({kind:"input.float_list",params:{
    values:{kind:"FloatList",value:[0,10,20,30,40,50]},user_text:{kind:"String",value:authored},
  }});
  expect(graphNode(r,2)?.kind).toBe("list.reverse_float");
  expect(wires(r)).toEqual([[id(1),"values",id(2),"values"],[id(2),"values",id(3),"panel"]]);
});

it.each([["0\n10\n",false],["0\n\n10",false],["0\ntext\n10",false],["0\n10",true]] as const)
  ("preserves %j (Multiline Data %s) as real text without dropping or inventing rows", (text,multiline) => {
    const r = load(panel(1,text,multiline)+reverse()+display);
    expect(graphNode(r,1)).toMatchObject({kind:"gh.unmapped",params:{user_text:{kind:"String",value:text}}});
    expect(wires(r)).toContainEqual([id(1),"panel",id(2),"values"]);
  });

it("does not replace a foreign Reverse label or silently drop a nonnumeric source from the stock component", () => {
  const foreign = load(panel(1,"0\n10",false)+reverse(item("Source",id(1)),id(9)));
  expect(graphNode(foreign,2)?.kind).toBe("gh.unmapped");
  const sphereGuid = "dabc854d-f50e-408a-b001-d043c7de151d";
  const r = load(obj(1,sphereGuid,"Sphere","<chunk name=\"param_output\">"+item("Name","Sphere")+"</chunk>")+reverse());
  expect(wires(r)).toContainEqual([id(1),"geometry",id(2),"values"]);
  expect(r.warnings).toEqual(expect.arrayContaining([expect.stringContaining("Preserved Grasshopper wire")]));
});

it("keeps authored port transformations instead of applying an unrelated plain reversal", () => {
  const r = load(panel(1,"0\n10",false)+reverse(item("Source",id(1))+item("Reverse","True"))+display);
  expect(graphNode(r,2)?.kind).toBe("gh.unmapped");
  expect(graphNode(r,1)?.kind).toBe("gh.unmapped");
  expect(r.graph.wires).toHaveLength(2);
});

it("accepts an exact single stored numeric branch and preserves unsupported stored rows", () => {
  const tree = (contents: string, count: number) => `<chunk name="PersistentData">${item("Count",1)}
    <chunk name="Branch">${item("Path","{0}")}${item("Count",count)}${contents}</chunk></chunk>`;
  const datum = (name: string, value: string | number) => `<chunk name="Item">${item(name,value,'type_code="6"')}</chunk>`;
  const ok = load(reverse(tree(datum("number",3)+datum("number",8),2)));
  expect(graphNode(ok,2)).toMatchObject({kind:"list.reverse_float",params:{values:{kind:"FloatList",value:[3,8]}}});
  const empty = load(reverse(tree("",0)));
  expect(graphNode(empty,2)).toMatchObject({kind:"list.reverse_float",params:{values:{kind:"FloatList",value:[]}}});
  const bad = load(reverse(tree(datum("text",""),1)));
  expect(graphNode(bad,2)).toMatchObject({kind:"gh.unmapped",params:{gh_reverse_persistent:{kind:"String",value:expect.stringContaining('"text"')}}});
});
