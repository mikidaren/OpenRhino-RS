import { expect, it } from "vitest";
import { parseGhxString } from "./ghImport";
import { exportBlueprintToGhx, ghxCurveNotice } from "./ghExport";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";
import { deserializeTomo3DProject } from "../projectIO";

const guid = "57da07bd-ecab-415d-9d86-af36d7073abc";
const id = "ea84503e-ecc8-49d1-8049-000000000089";
const item = (k: string, v: number | string) => `<item name="${k}">${v}</item>`;

function archive(interval: number, digits: number, value: number) {
  return `<Archive><chunk name="DefinitionObjects"><chunk name="Object">${item("GUID", guid)}<chunk name="Container">
    ${item("InstanceGuid", id)}${item("Name", "Number Slider")}
    <chunk name="Slider">${item("Interval", interval)}${item("Digits", digits)}
      ${item("Min", 6)}${item("Max", 24)}${item("Value", value)}</chunk>
  </chunk></chunk></chunk></Archive>`;
}

function fields(xml: string) {
  const slider=xml.match(/<chunk name="Slider">([\s\S]*?)<\/chunk>/)![1];
  return Object.fromEntries([...slider.matchAll(/<item name="(Interval|Digits|Min|Max|Value)"[^>]*>([^<]*)<\/item>/g)]
    .map(m=>[m[1],Number(m[2])]));
}
function reopen(raw: string) {
  const imported=parseGhxString(raw);
  const loaded=deserializeTomo3DProject(serializeStandaloneBlueprint(imported.graph,imported.commentGroups));
  if(!loaded.ok) throw Error(loaded.error);
  return loaded.project.blueprint;
}
const getSlider=(graph: ReturnType<typeof reopen>)=>graph.nodes.find(n=>n.kind.endsWith("_slider"))!;

it.each([[3, 3, 6], [2, 5, 7], [0, 1, 7.2]])("stores and replays accuracy %s, digits %s, raw value %s", (interval,digits,value) => {
  const graph=reopen(archive(interval,digits,value));
  const slider=getSlider(graph);
  expect(slider.kind).toBe("input.float_slider");
  expect(slider.params.value).toEqual({kind:"Float",value});
  const {xml}=exportBlueprintToGhx(graph);
  expect(fields(xml)).toEqual({Interval:interval,Digits:digits,Min:6,Max:24,Value:value});
  expect(getSlider(reopen(xml)).params.gh_slider_original).toEqual(slider.params.gh_slider_original);
});

it("keeps stale parity inert when current value or bounds are edited",()=>{
  const graph=reopen(archive(3,1,6));
  const slider=getSlider(graph);
  slider.params.value={kind:"Float",value:6.125};
  expect(fields(exportBlueprintToGhx(graph).xml)).toMatchObject({Interval:0,Digits:3,Value:6.125});
  expect(slider.params.gh_slider_original).toMatchObject({kind:"String"});
  expect(ghxCurveNotice(graph,false)).toContain("without the original parity or precision settings");
  slider.params.value={kind:"Float",value:6};
  slider.params.max={kind:"Float",value:26};
  expect(fields(exportBlueprintToGhx(graph).xml)).toMatchObject({Interval:0,Digits:3,Value:6,Max:26});
  slider.params.max={kind:"Float",value:24};
  expect(fields(exportBlueprintToGhx(graph).xml)).toMatchObject({Interval:3,Digits:1,Value:6,Max:24});
  expect(ghxCurveNotice(graph,false)).toBeNull();
});

// Canonical archives need no extra parameter; non-default Integer digits do.
it.each([[0, 7.125, "Float"], [1, 7, "Int"]] as const)("keeps the canonical stock parameter shape for accuracy %s", (interval, value, kind) => {
  const graph = reopen(archive(interval, 3, value));
  expect(getSlider(graph).params).toEqual({ value: { kind, value }, min: { kind, value: 6 }, max: { kind, value: 24 } });
  expect(fields(exportBlueprintToGhx(graph).xml)).toEqual({ Interval: interval, Digits: 3, Min: 6, Max: 24, Value: value });
});
it("retains non-default Integer digits without changing the live integer", () => {
  const graph = reopen(archive(1, 2, 7));
  expect(getSlider(graph).params.value).toEqual({ kind: "Int", value: 7 });
  expect(fields(exportBlueprintToGhx(graph).xml)).toEqual({ Interval: 1, Digits: 2, Min: 6, Max: 24, Value: 7 });
});
