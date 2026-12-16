import { expect, it } from "vitest";
import { mixedGroupPick } from "./mixedGroupPick";

const click: Parameters<typeof mixedGroupPick>[0] = {
  id: "panel", mode: "replace", groups: [{name:"Unit",ids:["panel","rail","seat"]}],
  instances: [], edit: null, layers: [], blocked: [],
  meshes: [{id:"panel"},{id:"seat",layer:"Parts"},{id:"old"}],
  curves: [{id:"rail",layer:"Details"},{id:"prior"}],
  selectedMeshIds: ["old"], selectedCurveIds: ["prior"],
};

it.each(["panel","rail"])("selects the same whole unit from %s, clearing both previous kinds", id => {
  expect(mixedGroupPick({...click,id})).toEqual({
    blocked:false, selectedMeshIds:["panel","seat"], selectedCurveIds:["rail"],
  });
});

it("adds/removes a group once and toggles a partial state as a unit", () => {
  const full = mixedGroupPick({...click,mode:"add"});
  expect(full).toEqual({blocked:false, selectedMeshIds:["old","panel","seat"], selectedCurveIds:["prior","rail"]});
  if (!full || full.blocked) throw Error("Expected a complete selection");
  for (const mode of ["remove","toggle"] as const) {
    expect(mixedGroupPick({...click,...full,id:"rail",mode,blocked:[]})).toEqual({
      blocked:false, selectedMeshIds:["old"], selectedCurveIds:["prior"],
    });
  }
  expect(mixedGroupPick({...click,mode:"toggle",selectedMeshIds:["old","panel"]})).toEqual(full);
  expect(click.selectedMeshIds).toEqual(["old"]);
});

it("does not partially select hidden, locked, deleted, stale or ambiguous members", () => {
  for (const patch of [
    {blocked:["seat"]}, {blocked:["rail"]}, {curves:[]}, {meshes:click.meshes.slice(0,1)},
    {layers:[{name:"parts",layerLocked:{}}]}, {layers:[{name:"Details",layerHidden:{}}]},
    {curves:[...click.curves,{id:"panel"}]}, {meshes:[...click.meshes,{id:"seat"}]},
    {instances:[{objectIds:["seat","old"]}]},
  ]) expect(mixedGroupPick({...click,...patch})).toEqual({blocked:true});
});

it("leaves ungrouped, single-kind and group edit picks to the existing handlers", () => {
  expect(mixedGroupPick({...click,id:"old",selectedCurveIds:[]})).toBeNull();
  expect(mixedGroupPick({...click,groups:[{name:"Only",ids:["seat","panel"]}]})).toBeNull();
  expect(mixedGroupPick({...click,edit:{kind:"group",name:"Unit",memberIds:["seat","panel","rail"]}})).toBeNull();
});

it("does not cut through a second group sharing a member", () => {
  const groups = [...click.groups,{name:"Other",ids:["seat","old"]}];
  expect(mixedGroupPick({...click,groups})).toEqual({blocked:true});
  expect(mixedGroupPick({...click,groups,id:"seat"})).toEqual({blocked:true});
});

it.each([
  ["old", ["old"], []],
  ["prior", [], ["prior"]],
] as const)("replaces an exact selected mixed group with standalone %s", (id, meshes, curves) => {
  const input = {...click, id, selectedMeshIds:["panel","seat"], selectedCurveIds:["rail"]};
  expect(mixedGroupPick(input)).toEqual({blocked:false, selectedMeshIds:meshes, selectedCurveIds:curves});
});

it("preserves normal click policy unless replacing both types with an available standalone hit", () => {
  const input = {...click, id:"old", selectedMeshIds:["panel","seat"], selectedCurveIds:["rail"]};
  for (const patch of [
    {mode:"add"}, {mode:"remove"}, {mode:"toggle"}, {selectedMeshIds:[]},
    {selectedCurveIds:[]}, {groups:[]}, {blocked:["old"]},
    {id:"absent"}, {instances:[{objectIds:["old"]}]}, {edit:{}},
  ] as const) expect(mixedGroupPick({...input,...patch})).toBeNull();
});

it("replaces the mixed-type arrival receipt after SKP import or SelLast", () => {
  const receipt = { selectedMeshIds:["panel","seat","old"], selectedCurveIds:["rail","prior"] };
  expect(mixedGroupPick({...click,...receipt,id:"old"})).toEqual({
    blocked:false, selectedMeshIds:["old"], selectedCurveIds:[],
  });
  expect(mixedGroupPick({...click,...receipt,id:"prior"})).toEqual({
    blocked:false, selectedMeshIds:[], selectedCurveIds:["prior"],
  });
});

it("uses per-object tag ownership, not the layer badge, for grouped and standalone hits",()=>{
  const layers=[
    {name:"Parts",layerLocked:{meshIds:["other-part"],curveIds:[]}},
    {name:"Details",layerHidden:{meshIds:[],curveIds:["other-detail"]}},
  ];
  expect(mixedGroupPick({...click,layers,blocked:["other-part","other-detail"]})).toEqual({
    blocked:false,selectedMeshIds:["panel","seat"],selectedCurveIds:["rail"],
  });
  const meshes=click.meshes.map(m=>m.id==="old"?{...m,layer:"Parts"}:m);
  expect(mixedGroupPick({...click,layers,id:"old",meshes})).toEqual({
    blocked:false,selectedMeshIds:["old"],selectedCurveIds:[],
  });
  expect(mixedGroupPick({...click,layers,blocked:["seat"]})).toEqual({blocked:true});
  expect(mixedGroupPick({...click,layers:[{name:"Parts",layerLocked:{meshIds:["seat"],curveIds:[]}}]})).toEqual({blocked:true});
});
