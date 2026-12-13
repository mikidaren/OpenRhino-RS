import { expect,it } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import { meshCsg } from "../../core/geometry/meshCsg";
import { captureBooleanPair } from "./booleanPair";
import type { MeshTargetScope } from "./meshTargets";
const base={...makeBox(2,3,4,{x:0,y:0,z:0}),id:"z"};
const tool={...makeBox(2,6,8,{x:1,y:0,z:0}),id:"a"};
const keep={...base,id:"keep"};
function scene():MeshTargetScope {
  return {session:{},revision:1,mixed:false,blocked:new Set(),selectedMeshIds:["a","z"],
    sceneMeshes:[base,keep,tool],groups:[],instances:[{objectIds:["keep"]}],
    history:new Map(),layers:[],previews:[]};
}
it("preserves scene roles independently of click order, object name or ID",()=>{
  const s=scene();
  for(const [items,expected] of [[[base,keep,tool],[-1,0]],[[tool,keep,base],[0,2]]] as const){
    const pair=captureBooleanPair({...s,sceneMeshes:[...items]})!;
    const xs=meshCsg("Difference",pair.a,pair.b).positions.map(p=>p[0]);
    expect([Math.min(...xs),Math.max(...xs)]).toEqual(expected);
  }
});
it("protects either operand, rejects extras and revalidates the pair before publication",()=>{
  const s=scene(),pair=captureBooleanPair(s)!;
  for(const update of [{instances:[{objectIds:["a"]}]},{history:new Map([["z","keep"]])},
    {history:new Map([["keep","a"]])},{selectedMeshIds:["z","z"]},
    {instances:[],selectedMeshIds:["z","a","keep"]},{selectedMeshIds:["z"]}])
    expect(captureBooleanPair({...s,...update})).toBeNull();
  for(const update of [{session:{}},{revision:2},{instances:[],selectedMeshIds:["z","keep"]},
    {blocked:new Set(["a"])},{history:new Map([["a","z"]])}])
    expect(pair.matches({...s,...update})).toBe(false);
});
