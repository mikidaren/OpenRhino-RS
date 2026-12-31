import { expect, it } from "vitest";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx } from "./ghExport";

const sliderGuid = "57da07bd-ecab-415d-9d86-af36d7073abc";
const seriesGuid = "e64c5fb1-845c-4ab1-8911-5f338516ba67";
const id = (n: number) => `ea84503e-ecc8-49d1-8049-${String(n).padStart(12, "0")}`;
const item = (key: string, value: string | number) => `<item name="${key}">${value}</item>`;
const object = (n: number, guid: string, name: string, payload: string) =>
  `<chunk name="Object">${item("GUID", guid)}<chunk name="Container">${item("InstanceGuid", id(n))}${item("Name", name)}${payload}</chunk></chunk>`;
const stockSlider = (n: number, interval: number, value: number, extra = "") =>
  object(n, sliderGuid, "Number Slider", extra + `<chunks count="1"><chunk name="Slider"><items count="5">
    ${item("Digits", 3)}${item("Interval", interval)}${item("Min", -10)}${item("Max", 20)}${item("Value", value)}
  </items></chunk></chunks>`);
const series = object(3, seriesGuid, "Series", ["Start", "Step", "Count"].map((name,i) =>
  `<chunk name="param_input">${item("Name",name)}${item("NickName",["S","N","C"][i])}
  ${item("InstanceGuid",id(31+i))}${i > 0 ? item("Source",id(i === 1 ? 2 : 1)) : ""}</chunk>`).join(""));
const archive = (...objects: string[]) => `<Archive><chunk name="DefinitionObjects">${objects.join("")}</chunk></Archive>`;

it("keeps stock integer and float editing accuracy, signed values, limits and Series wires", () => {
  const {graph} = parseGhxString(archive(stockSlider(1, 1, -6), stockSlider(2, 0, -2.75), series));
  expect(graph.nodes.find(n => n.id === id(1))).toMatchObject({kind:"input.int_slider",params:{
    value:{kind:"Int",value:-6},min:{kind:"Int",value:-10},max:{kind:"Int",value:20},
  }});
  expect(graph.nodes.find(n => n.id === id(2))).toMatchObject({kind:"input.float_slider",params:{
    value:{kind:"Float",value:-2.75},min:{kind:"Float",value:-10},max:{kind:"Float",value:20},
  }});
  expect(graph.wires).toEqual(expect.arrayContaining([
    expect.objectContaining({from_node:id(1),from_pin:"value",to_node:id(3),to_pin:"count"}),
    expect.objectContaining({from_node:id(2),from_pin:"value",to_node:id(3),to_pin:"step"}),
  ]));
});

it("keeps the original integer accuracy through GHX export and reload", () => {
  const {graph} = parseGhxString(archive(stockSlider(1,1,-6)));
  const {xml} = exportBlueprintToGhx(graph);
  expect(xml).toMatch(/<item name="Interval"[^>]*>1<\/item>/);
  expect(parseGhxString(xml).graph.nodes.find(n => n.kind.endsWith("_slider"))).toMatchObject({
    kind:"input.int_slider", params:graph.nodes.find(n => n.id === id(1))!.params,
  });
});
