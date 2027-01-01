import {expect,it,vi} from "vitest";
import {createExactGroupInteractionV2,exactGroupEntityIdsV2,exactGroupPickSetsV2,exactGroupInspectorSummaryV2,
  prepareExactGroupEditV2,type ExactGroupGraphV2} from "./exactGroupEditV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

const layer={id:"layer",name:"Default",parent:null,material:null,visible:true,locked:false,color:[12,15,18,0],
  plot_color:[0,0,0,0],plot_weight_mm:0,expanded:true} as const;
const object=(id:string,entityId:string)=>({id,entityId,owner:{kind:"model" as const},name:id,mode:"normal" as const,
  layer:layer.id,material:null,material_source:"layer" as const});
const graph=(groups:ExactGroupGraphV2["groups"]=[]):ExactGroupGraphV2 => ({
  status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers:[layer],
  groups,materials:[],definitions:[],instances:[],definitionViews:[],
  objects:[object("a","line"),object("b","body"),object("c","surface"),object("d","outside")],
});
const frame=(documentGraph:ExactGroupGraphV2,revision=1,documentId="model"):KernelReadProjectionV2 => ({
  documentGraph,revision,documentId,caches:[],curveCaches:[],unavailable:[],undoDepth:1,redoDepth:0,
});
const set={id:"sub",name:"Lower",members:["a","b"]}, parent={id:"parent",name:"Upper",members:["sub","c"]};
const uuid="831a615c-44f8-4c71-8bb5-d70f48599101";

it("sends native document IDs (never geometry identities) for a mixed group",()=>{
  const mint=vi.fn(()=>uuid);
  expect(prepareExactGroupEditV2("Group",graph(),["a","b"],{Name:" Core "},mint)).toEqual({
    kind:"ready",edit:{kind:"group",edit:{op:"group",id:uuid,name:"Core",members:["a","b"]}},
  });
  expect(mint).toHaveBeenCalledOnce();
  expect(prepareExactGroupEditV2("Group",graph(),["line","body"],{},mint)).toMatchObject({kind:"refused"});
  expect(prepareExactGroupEditV2("Group",graph(),["a","a"],{},mint)).toMatchObject({kind:"refused"});
});

it("nests a previously selected complete group instead of flattening native membership",()=>{
  expect(prepareExactGroupEditV2("Group",graph([set]),["a","b","c"],{},()=>uuid)).toMatchObject({
    kind:"ready",edit:{kind:"group",edit:{op:"group",members:["sub","c"]}},
  });
});

it("targets the exact selected group atomically and refuses an ambiguous combined Ungroup",()=>{
  const other={id:"other",name:"Second",members:["d","c"]};
  expect(prepareExactGroupEditV2("Ungroup",graph([set,parent]),["a","b","c"])).toEqual({
    kind:"ready",edit:{kind:"group",edit:{op:"ungroup",id:"parent"}},
  });
  expect(prepareExactGroupEditV2("Ungroup",graph([set,other]),["a","b","c","d"])).toMatchObject({
    kind:"refused",reason:expect.stringContaining("one"),
  });
});

it("expands whole-object hits through native nested groups but isolates leaves inside edit mode",()=>{
  const view=frame(graph([set,parent]));
  expect(exactGroupEntityIdsV2(view,["line"])).toEqual(["line","body","surface"]);
  expect(exactGroupEntityIdsV2(view,["line","surface","outside"])).toEqual(["line","body","surface","outside"]);
  expect(exactGroupInspectorSummaryV2(view,["line","body","surface"])).toEqual({name:"Upper",memberCount:3});
  const edit=createExactGroupInteractionV2();
  expect(edit.doubleClick(view,["line","body","surface"])).toEqual({kind:"enter",name:"Upper"});
  // SketchUp-style edit mode expands direct child sub-groups; outside hits are filtered out.
  expect(exactGroupEntityIdsV2(view,["body","outside"],edit.current(view))).toEqual(["line","body"]);
  expect(exactGroupEntityIdsV2(view,["surface","outside"],edit.current(view))).toEqual(["surface"]);
  // Drilling into the nested child group isolates its own leaves and steps back out one level.
  expect(edit.doubleClick(view,["line","body"])).toEqual({kind:"enter",name:"Lower"});
  expect(exactGroupEntityIdsV2(view,["body","outside"],edit.current(view))).toEqual(["body"]);
  expect(edit.state(view)?.breadcrumb).toBe("Upper › Lower");
  expect(edit.exit()).toBe(true);
  expect(edit.current(view)).toBe("parent");
  expect(edit.current(frame(graph([set,parent]),2))).toBe("parent");
  expect(edit.exit()).toBe(true);
  expect(edit.current(view)).toBeUndefined();
  expect(edit.doubleClick(view,["line","body","surface"])).toEqual({kind:"enter",name:"Upper"});
  expect(edit.doubleClick(view,[])).toEqual({kind:"exit"});
});

it("does not let a stale group editing context cross document ownership or an Undo removing the group",()=>{
  const view=frame(graph([set,parent]));
  const edit=createExactGroupInteractionV2();
  edit.doubleClick(view,["line","body","surface"]);
  expect(edit.current(frame(graph([set,parent]),1,"another document"))).toBeUndefined();
  edit.doubleClick(view,["line","body","surface"]);
  expect(edit.current(frame(graph([set]),2))).toBeUndefined();
});


it.each([257,1024])("groups and ungroups %i authored members without scope truncation",count=>{
  const objects=Array.from({length:count},(_,i)=>object("doc-"+i,"body-"+i));
  const g={...graph(),objects};const ids=objects.map(o=>o.id);const entities=objects.map(o=>o.entityId);
  const plan=prepareExactGroupEditV2("Group",g,ids,{Name:"Large"},()=>uuid);
  expect(plan).toMatchObject({kind:"ready",edit:{kind:"group",edit:{op:"group",members:ids}}});
  const grouped={...g,groups:[{id:uuid,name:"Large",members:ids}]};
  expect(exactGroupEntityIdsV2(frame(grouped),entities)).toEqual(entities);
  expect(prepareExactGroupEditV2("Ungroup",grouped,ids)).toEqual({kind:"ready",edit:{kind:"group",edit:{op:"ungroup",id:uuid}}});
  expect(prepareExactGroupEditV2("Group",{...g,objects:[...objects.slice(0,-1),{...objects[count-1],mode:"locked"}]},ids,{},()=>uuid)).toMatchObject({kind:"refused"});
});


it("deduplicates complete group pick sets without merging overlapping authorization scopes",()=>{
  const objects=Array.from({length:10000},(_,i)=>object("doc-"+i,"body-"+i));
  const members=objects.map(o=>o.id),entities=objects.map(o=>o.entityId);
  const large={id:"large",name:"Large",members};
  const g={...graph(),objects,groups:[large]};
  expect(exactGroupPickSetsV2(frame(g),entities)).toEqual([entities]);
  // Every distinct outermost-parent combination is still independently checked
  // against the viewport's authenticated visible member receipts.
  const overlapping=frame(graph([{id:"left",name:"Left",members:["a","b"]},{id:"right",name:"Right",members:["b","c"]}]));
  expect(exactGroupPickSetsV2(overlapping,["line","body","surface","outside"])).toEqual([
    ["line","body"],["line","body","surface"],["body","surface"],["outside"],
  ]);
  const nested=frame(graph([set,parent]));
  expect(exactGroupPickSetsV2(nested,["line","body","surface","outside"],"parent")).toEqual([["line","body"],["surface"]]);
});
