import {expect,it} from "vitest";
import type {CanonicalBody} from "../../api/canonicalKernel";
import {makeBox} from "../../core/geometry/meshBuilders";
import {defaultArchProps} from "../../rhino/arch";
import {DocumentStore} from "../documentStore";
import {ExactDocumentRegistry} from "./exactDocument";
import type {ExactDeleteScope} from "./exactDelete";
import {prepareExactSplit,stageExactSplit} from "./exactSplit";

// Ownership-only test doubles. Kernel tests certify the geometry and identity rows.
function block(id:string,h=1,z=0){
  const body={format:"tomo.brep/1",placement:{origin:{x:0,y:0,z}},shell:{id},
    vertices:[{point:[0,0,0]},{point:[1,2,h]}]} as CanonicalBody;
  const mesh={...makeBox(1,2,h,{x:0,y:0,z:z+h/2}),id,layer:"L"};
  return {owner:{shellId:id,volume:2*h,triangleFaceIds:Array(12).fill(id+"/top"),
    archive:{version:"canonical" as const,body}},mesh};
}
const ids={lowerShellId:"lo",upperShellId:"hi"};
function fixture(){
  const a=block("a"), b=block("b"), lower=block("lo",.4), upper=block("hi",.6,.4);
  const registry=ExactDocumentRegistry.from([b.owner,a.owner]);
  const scope:ExactDeleteScope={session:{},revision:1,sceneMeshes:[a.mesh,b.mesh],
    selectedMeshIds:["a"],blocked:new Set(["b"]),mixed:false,
    layers:[{name:"L",color:[1,2,3]}],groups:[],instances:[],previews:[],history:new Map(),
    archPropsMap:{a:{...defaultArchProps(a.mesh),customColor:"#112233"},b:defaultArchProps(b.mesh)}};
  const plan=prepareExactSplit(registry,scope,ids,.4)!;
  return {a,b,registry,scope,plan,lower,upper};
}

it("one paired commit, Undo and Redo preserve independent orders, exact identities and neighbour references",()=>{
  const {scope,registry,plan,lower,upper,b}=fixture();
  const store=new DocumentStore<string[]>();
  let selection=scope.selectedMeshIds;
  const read=()=>selection, apply=(next:string[])=>{selection=next;};
  store.commit({sceneMeshes:scope.sceneMeshes,sceneCurves:[],exactRegistry:registry},read,()=>{},"replace");
  const original=store.getSnapshot();
  const result=stageExactSplit(plan,registry,scope,{lower,upper})!;
  expect(result.sceneMeshes.map(m=>m.id)).toEqual(["lo","hi","b"]);
  expect(result.exactRegistry.projectBodies().canonicalBodies!.map(g=>g.shell.id)).toEqual(["b","lo","hi"]);
  expect(result.exactRegistry.get("b")).toBe(registry.get("b"));
  expect(result.exactRegistry.origins.get("b")).toBe(registry.origins.get("b"));
  expect(result.sceneMeshes[2]).toBe(b.mesh);
  expect(result.archPropsMap).toEqual({lo:scope.archPropsMap.a,hi:scope.archPropsMap.a,b:scope.archPropsMap.b});
  expect(result.archPropsMap.lo).not.toBe(result.archPropsMap.hi);
  expect(result.archPropsMap.b).toBe(scope.archPropsMap.b);
  expect(result.selectedCurveIds).toEqual([]);
  store.commit(result,read,()=>apply(result.selectedMeshIds));
  expect(selection).toEqual([]);
  const after=store.getSnapshot();
  expect(after.exactRegistry!.get("a")).toBeUndefined();
  expect(store.undo(read,apply)).toBe(true);
  expect(store.getSnapshot()).toBe(original);
  expect(store.getSnapshot().exactRegistry!.get("a")).toBe(registry.get("a"));
  expect(selection).toEqual(["a"]);
  expect(store.undo(read,apply)).toBe(false);
  expect(store.redo(read,apply)).toBe(true);
  expect(store.getSnapshot()).toBe(after);
  expect(selection).toEqual([]);
  expect(store.redo(read,apply)).toBe(false);
});

const invalid:Record<string,Partial<ExactDeleteScope>>={
  none:{selectedMeshIds:[]},duplicate:{selectedMeshIds:["a","a"]},other:{selectedMeshIds:["unknown"]},
  multiple:{selectedMeshIds:["a","b"],blocked:new Set()},component:{mixed:true},
  blocked:{blocked:new Set(["a"])},absentLayer:{layers:[]},
  layerHidden:{layers:[{name:"L",color:[1,2,3],layerHidden:{meshIds:[],curveIds:[]}}]},
  layerLocked:{layers:[{name:"L",color:[1,2,3],layerLocked:{meshIds:[],curveIds:[]}}]},
  block:{instances:[{objectIds:["a"]}]},group:{groups:[{ids:["a"]}]},history:{history:new Map([["child","a"]])},
  preview:{previews:[block("a").mesh]},orphan:{sceneMeshes:[block("a").mesh]},
};
it.each(Object.entries(invalid))("refuses %s before dispatch and again on receipt",(_,change)=>{
  const {scope,registry,plan,lower,upper}=fixture();
  const live={...scope,...change};
  expect(prepareExactSplit(registry,live,ids,.4)).toBeNull();
  expect(stageExactSplit(plan,registry,live,{lower,upper})).toBeNull();
});

it("rejects reused IDs, invalid distances and late same-ID reselection, revision, registry or generation",()=>{
  const {scope,registry,plan,lower,upper}=fixture();
  for(const id of ["a","b","hi",""])
    expect(prepareExactSplit(registry,scope,{...ids,lowerShellId:id},.4)).toBeNull();
  for(const z of [0,-1,1,NaN,Infinity]) expect(prepareExactSplit(registry,scope,ids,z)).toBeNull();
  for(const change of [{selectedMeshIds:["a"]},{session:{}},{revision:2}])
    expect(stageExactSplit(plan,registry,{...scope,...change},{lower,upper})).toBeNull();
  expect(stageExactSplit(plan,fixture().registry,scope,{lower,upper})).toBeNull();
});

it("rejects partial, duplicate, reversed, colliding and mismatched child pairs before publication",()=>{
  const {scope,registry,plan,lower,upper,b}=fixture();
  for(const parts of [{lower},{upper},{lower,upper:lower},{lower:upper,upper:lower},{lower,upper:b},
    {lower,upper:block("hi",.7)}, {lower:block("lo",.6),upper:block("hi",.4)},
    {lower,upper:{...upper,mesh:lower.mesh}},
    {lower,upper:{...upper,mesh:{...upper.mesh,layer:"other"}}},
    {lower,upper:{...upper,mesh:{...upper.mesh,indices:[]}}},
    {lower,upper:{...upper,owner:{...upper.owner,archive:b.owner.archive}}}])
    expect(stageExactSplit(plan,registry,scope,parts)).toBeNull();
  expect(()=>registry.withSplit("a",lower.owner,b.owner)).toThrow();
  expect(()=>registry.withSplit("a",lower.owner,lower.owner)).toThrow();
  expect(registry.get("a")).toBeDefined();
  expect(registry.get("lo")).toBeUndefined();
});

it("copies only persisted architectural fields, not extension links or transient receipts",()=>{
  const {scope,registry,plan,lower,upper}=fixture();
  Object.assign(scope.archPropsMap.a!,{sourceLink:"old"});
  Object.assign(lower.owner,{identity:{source:"a"}});
  const result=stageExactSplit(plan,registry,scope,{lower,upper})!;
  for(const id of ["lo","hi"]) {
    expect(result.archPropsMap[id]?.customColor).toBe("#112233");
    expect(result.archPropsMap[id]).not.toHaveProperty("sourceLink");
    expect(result.exactRegistry.get(id)).not.toHaveProperty("identity");
  }
  expect(scope.archPropsMap.a).toHaveProperty("sourceLink");
});
