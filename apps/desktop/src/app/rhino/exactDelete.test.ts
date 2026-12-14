import {defaultArchProps} from "../../rhino/arch";
import {expect,it} from "vitest";
import {makeBox} from "../../core/geometry/meshBuilders";
import {DocumentHistory} from "../documentHistory";
import {ExactDocumentRegistry} from "./exactDocument";
import {stageExactDelete, type ExactDeleteScope} from "./exactDelete";
import type {ExactOwner} from "./prismArchive";

const owner=(shellId:string):ExactOwner=>({shellId,volume:6,triangleFaceIds:Array(12).fill(shellId+"/face/z+"),
  archive:{version:1,unit:"m",body:{shellId,solid:{opaque:true}}}});
const registry=ExactDocumentRegistry.from([owner("b"),owner("a")]);
const [a,b]=["a","b"].map(id=>({...makeBox(1,2,3,{x:0,y:0,z:1.5}),id,layer:id}));
const scene: ExactDeleteScope={
  session:{},revision:2,mixed:false,selectedMeshIds:["a","b"],sceneMeshes:[a!,b!],blocked:new Set(),
  layers:["a","b"].map(name=>({name,color:[1,2,3]})),groups:[],instances:[],history:new Map(),previews:[],
  archPropsMap:{},
};
const invalid:Record<string,Partial<ExactDeleteScope>>={
  empty:{selectedMeshIds:[]},duplicate:{selectedMeshIds:["a","a"]},unknown:{selectedMeshIds:["a","z"]},
  componentOrMixed:{mixed:true},hiddenOrLockedOne:{blocked:new Set(["b"])},
  lockedLayer:{layers:[scene.layers[0]!,{...scene.layers[1]!,layerLocked:{meshIds:[],curveIds:[]}}]},
  hiddenLayer:{layers:[scene.layers[0]!,{...scene.layers[1]!,layerHidden:{meshIds:[],curveIds:[]}}]},
  missingLayer:{layers:scene.layers.slice(0,1)},preview:{previews:[a!]},
  orphan:{sceneMeshes:[a!]},duplicateCache:{sceneMeshes:[a!,a!]},wrongOwner:{sceneMeshes:[a!,{...b!,id:"other"}]},
  linked:{history:new Map([["b","a"]])},instance:{instances:[{objectIds:["a"]}]},group:{groups:[{ids:["b"]}]},
};
it.each(Object.entries(invalid))("refuses entire selection: %s",(_,patch)=>{
  expect(stageExactDelete(registry,{...scene,...patch})).toBeNull();
  expect(registry.size).toBe(2);
});

it("deletes in one step, retaining the locked sibling and dropping only deleted metadata",()=>{
  const archPropsMap={a:defaultArchProps(a),b:defaultArchProps(b)};
  const result=stageExactDelete(registry,{...scene,selectedMeshIds:["b"],blocked:new Set(["a"]),archPropsMap})!;
  expect(result.exactRegistry?.get("a")).toBe(registry.get("a"));
  expect(result.exactRegistry?.get("b")).toBeUndefined();
  expect(result.sceneMeshes).toHaveLength(1);
  expect(result.sceneMeshes[0]).toBe(a);
  expect(result.archPropsMap).toEqual({a:archPropsMap.a});
  expect(archPropsMap.b).toBeDefined();
  expect(result.selectedMeshIds).toEqual([]);
  expect(stageExactDelete(result.exactRegistry!,{...scene,sceneMeshes:[a!],selectedMeshIds:["a"]})!.exactRegistry).toBeNull();
});

it("whole-batch removal ends exact mode and one undo restores the same immutable owners",()=>{
  const history=new DocumentHistory<ExactDocumentRegistry|null>();
  let current:ExactDocumentRegistry|null=registry;
  const read=()=>current, restore=(next:typeof current|null)=>{current=next;};
  const patch=stageExactDelete(registry,scene)!;
  history.commit(read,()=>restore(patch.exactRegistry));
  expect(current).toBeNull();
  expect(patch.sceneMeshes).toEqual([]);
  history.undo(read,restore);
  expect(current).toBe(registry);
  expect(history.undo(read,restore)).toBe(false);
  history.redo(read,restore);
  expect(current).toBeNull();
});
