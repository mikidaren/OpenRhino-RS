import {expect,it} from "vitest";
import {planGroupEditEntrySelection} from "./groupEditSelection";

const group={kind:"group",name:"Module",memberIds:[
  "panel","helper","a","b","c","d","gone","missing","stale-namespace","panel",
]};
const meshes=["panel","a","b","gone","stale-namespace","outside"].map(id=>({id}));
const curves=["helper","c","d","stale-namespace","unrelated"].map(id=>({id}));
const scene={meshes,curves,hiddenMeshes:["a"],lockedMeshes:["b"],deletedMeshes:["gone"],
  hiddenCurves:["c"],lockedCurves:["d"]};

it("preselects only live visible unlocked members without narrowing the edit owner",()=>{
  const members=[...group.memberIds];
  expect(planGroupEditEntrySelection(group.memberIds,scene)).toEqual({
    selectedMeshIds:["panel"], selectedCurveIds:["helper"],
  });
  expect(group.memberIds).toEqual(members);
});

it("returns an empty selection rather than allowing hidden or locked targets",()=>{
  expect(planGroupEditEntrySelection(group.memberIds,{
    ...scene,hiddenMeshes:[...scene.hiddenMeshes,"panel"],lockedCurves:[...scene.lockedCurves,"helper"],
  })).toEqual({selectedMeshIds:[],selectedCurveIds:[]});
});
