import { expect, it } from "vitest";
import { blockMemberIndex } from "../core/projectRelations";
import { deserializeOpenRhinoProject,serializeOpenRhinoProjectStrict,type OpenRhinoProjectState } from "../core/projectIO";
import { makeBox } from "../core/geometry/meshBuilders";
import { defaultArchProps } from "../rhino/arch";

const mesh = {...makeBox(2,1,3,{x:0,y:0,z:0}),id:"panel"};
const props = {...defaultArchProps(mesh),level:"L2",mark:"W01",comments:"double",customOpacity:.45};
const state:OpenRhinoProjectState = {
  meshes:[mesh],archPropsMap:{panel:props,preview:props},groups:[{name:"G",ids:["panel"]}],
  blocks:[{name:"Window",basePoint:[0,0,0],curves:[],meshes:[mesh]}],
  blockInstances:[{id:"i",blockName:"Window",objectIds:["panel"],insertion:[0,0,0],scale:1,angleDeg:0}],
};
const read = (p:unknown) => deserializeOpenRhinoProject(JSON.stringify(p));

it("round-trips formal properties and rebuilds membership from aliases",()=>{
  const saved = JSON.parse(serializeOpenRhinoProjectStrict(state));
  expect(saved.archPropsMap).toEqual({panel:props});
  delete saved.blockInstances[0].objectIds;
  delete saved.blockInstances[0].id;
  const result = read(saved);
  if (!result.ok) throw Error(result.error);
  expect(result.project.archPropsMap).toEqual({panel:props});
  expect(blockMemberIndex(result.project.blockInstances!).get("panel")).toBe("i");
  expect(result.project.groups?.[0].ids).toEqual(["panel"]);
  expect(result.project).not.toHaveProperty("blockObjectMap");
});

it("rejects duplicate ownership, duplicate member IDs, conflicting aliases and broken references",()=>{
  const saved = JSON.parse(serializeOpenRhinoProjectStrict(state));
  const a = state.blockInstances![0];
  for (const blockInstances of [[a,{...a,id:"j"}],[{...a,objectIds:["panel","panel"]}],
    [{...a,memberIds:["other"]}],[{...a,objectIds:["missing"]}],[{...a,blockName:"missing"}]]) {
    expect(read({...saved,blockInstances}).ok).toBe(false);
    expect(()=>serializeOpenRhinoProjectStrict({...state,blockInstances})).toThrow(/blockInstances/);
  }
});

it("preserves old files lacking properties; rejects invalid authored offsets",()=>{
  const saved = JSON.parse(serializeOpenRhinoProjectStrict(state));
  delete saved.archPropsMap;
  expect(read(saved).ok).toBe(true);
  expect(()=>serializeOpenRhinoProjectStrict({...state,archPropsMap:{panel:{...props,baseOffset:NaN}}})).toThrow(/panel.baseOffset/);
});
