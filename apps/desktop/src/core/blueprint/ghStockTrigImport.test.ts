import { expect, it } from "vitest";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";

const sine = "7663efbb-d9b8-4c6a-a0da-c3750a7bbe77";
const cosine = "d2d2a900-780c-4d58-9a35-1f9d8d35df6f";
const id = (n: number) => `18f2a4b6-db35-4c73-a9c1-${n.toString(16).padStart(12,"0")}`;
const item = (name: string, value: string | number) => `<item name="${name}">${value}</item>`;
const component = (n: number, guid: string, name: string, body: string) =>
  `<chunk name="Object">${item("GUID",guid)}<chunk name="Container">${item("Name",name)}${item("InstanceGuid",id(n))}${body}</chunk></chunk>`;
const port = (direction: string, n: number, name: string, nick: string, body = "") =>
  `<chunk name="param_${direction}" index="0">${item("InstanceGuid",id(n))}${item("Name",name)}${item("NickName",nick)}${body}</chunk>`;
const numberData = (value: number) => `<chunk name="PersistentData">${item("Count",1)}<chunk name="Branch">${item("Path","{0}")}${item("Count",1)}<chunk name="Item"><item name="number" type_code="6">${value}</item></chunk></chunk></chunk>`;
function fixture(guid: string, name: string, degrees: boolean, angle: number, live = true) {
  const input = live ? component(1,"3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312","Number",numberData(angle)) : "";
  const trig = component(2,guid,name,
    port("input",21,"Value","x",item("UseDegrees",degrees?"True":"False")+(live?item("Source",id(1)):numberData(angle)))+
    port("output",22,"Result","y"));
  const sink = component(3,"59112d09-728e-4c63-a120-70a73b15b123","Multiplication",port("input",31,"A","A",item("Source",id(22))));
  return `<Archive><chunk name="DefinitionObjects">${input}${trig}${sink}</chunk></Archive>`;
}

it.each([[sine,"Sine","sin"],[cosine,"Cosine","cos"]])(
  "preserves official %s %s, live units, and its single Result across two GHX saves",
  (guid,name,pin) => {
    for (const degrees of [true,false]) {
      let graph = parseGhxString(fixture(guid,name,degrees,degrees?60:Math.PI/3)).graph;
      for (let i=0;i<3;i++) {
        const node=graph.nodes.find(node=>node.params.gh_trig_output?.kind==="String")!;
        expect(node.params.gh_trig_output).toEqual({kind:"String",value:pin});
        expect(node.params.gh_trig_degrees).toEqual({kind:"Bool",value:degrees});
        const adapters=graph.nodes.filter(node=>node.params.gh_trig_angle_target?.kind==="String");
        expect(adapters).toHaveLength(degrees?0:1);
        expect(graph.wires.find(w=>w.to_node===node.id)?.to_pin).toBe("angle_deg");
        expect(graph.wires.find(w=>w.from_node===node.id)?.from_pin).toBe(pin);
        const {xml}=exportBlueprintToGhx(graph);
        expect(xml).toContain(guid);
        expect(xml).toContain(`name="UseDegrees" type_name="gh_bool" type_code="1">${degrees?"true":"false"}</item>`);
        graph=parseGhxString(xml).graph;
      }
    }
  }
);

it.each([true,false])("retains an unconnected scalar cosine's literal and original units (%s)", degrees => {
  const angle=degrees?60:Math.PI/3;
  const graph=parseGhxString(fixture(cosine,"Cosine",degrees,angle,false)).graph;
  const expected = {kind:"Float",value:degrees?angle:angle*(180/Math.PI)};
  expect(graph.nodes.find(n=>n.kind==="math.sin_cos")?.params.angle_deg).toEqual(expected);
  const again=parseGhxString(exportBlueprintToGhx(graph).xml).graph.nodes.find(n=>n.kind==="math.sin_cos");
  expect(again?.params.angle_deg).toEqual(expected);
  expect(again?.params.gh_trig_original_angle).toEqual({kind:"Float",value:angle});
  expect(again?.params.gh_trig_degrees).toEqual({kind:"Bool",value:degrees});
});

it("leaves an edited multiplier live and writes an already-degree stock socket", () => {
  const graph=parseGhxString(fixture(cosine,"Cosine",false,Math.PI/3)).graph;
  const helper=graph.nodes.find(n=>n.params.gh_trig_angle_target?.kind==="String")!;
  helper.params.b={kind:"Float",value:42};
  const {xml}=exportBlueprintToGhx(graph);
  const again=parseGhxString(xml).graph;
  expect(again.nodes.find(n=>n.kind==="math.sin_cos")?.params.gh_trig_degrees).toEqual({kind:"Bool",value:true});
  expect(again.nodes.filter(n=>n.params.gh_trig_angle_target?.kind==="String")).toHaveLength(0);
  expect(again.nodes.some(n=>n.kind==="math.mul" && n.params.b?.kind==="Float" && n.params.b.value===42)).toBe(true);
});

it("keeps an authored angle list as an unsupported archive instead of taking its first value", () => {
  const list = fixture(cosine,"Cosine",false,0.25,false)
    .replace('<item name="Path">{0}</item><item name="Count">1</item>',
      '<item name="Path">{0}</item><item name="Count">2</item>')
    .replace('</item></chunk></chunk></chunk></chunk>', '</item></chunk><chunk name="Item"><item name="number" type_code="6">0.75</item></chunk></chunk></chunk></chunk>');
  const r = parseGhxString(list);
  const archived = r.graph.nodes.find(n=>n.id===id(2))!;
  expect(archived.kind).toBe("gh.unmapped");
  expect(archived.params.gh_trig_angle_archive).toMatchObject({kind:"String",value:expect.stringContaining("0.25")});
  expect(archived.params.gh_trig_angle_archive).toMatchObject({kind:"String",value:expect.stringContaining("0.75")});
  expect(r.warnings).toContainEqual(expect.stringContaining("authored angle list"));
  expect(r.graph.wires).toContainEqual(expect.objectContaining({from_node:id(2),to_node:id(3)}));
});

it("keeps both native outputs in TOMO GHX after editing a stock single-output node", () => {
  const graph=parseGhxString(fixture(cosine,"Cosine",false,Math.PI/3)).graph;
  graph.wires.push({id:"second-output",from_node:id(2),from_pin:"sin",to_node:id(3),to_pin:"b"});
  const reopened=parseGhxString(exportBlueprintToGhx(graph).xml).graph;
  const trig=reopened.nodes.find(n=>n.kind==="math.sin_cos")!;
  const multiplier=reopened.nodes.find(n=>n.kind==="math.mul" &&
    reopened.wires.filter(w=>w.from_node===trig.id && w.to_node===n.id).length===2)!;
  expect(reopened.wires.filter(w=>w.from_node===trig.id && w.to_node===multiplier.id).map(w=>[w.from_pin,w.to_pin]).sort())
    .toEqual([["cos","a"],["sin","b"]]);
  const incoming=reopened.wires.find(w=>w.to_node===trig.id && w.to_pin==="angle_deg");
  expect(reopened.nodes.find(n=>n.id===incoming?.from_node)?.params.b).toEqual({kind:"Float",value:180/Math.PI});
});

it("uses the existing generic projection for an authored native Sin/Cos", () => {
  const graph=parseGhxString(fixture(cosine,"Cosine",true,60)).graph;
  const trig=graph.nodes.find(n=>n.kind==="math.sin_cos")!;
  trig.params={};
  graph.wires.push({id:"second-output",from_node:id(2),from_pin:"sin",to_node:id(3),to_pin:"b"});
  const {xml}=exportBlueprintToGhx(graph);
  expect(xml).not.toContain("UseDegrees");
  const reopened=parseGhxString(xml).graph;
  const native=reopened.nodes.find(n=>n.kind==="math.sin_cos")!;
  expect(reopened.wires.filter(w=>w.from_node===native.id).map(w=>w.from_pin).sort()).toEqual(["cos","sin"]);
});
