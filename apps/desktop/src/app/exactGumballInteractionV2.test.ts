import {describe,it,expect,vi} from "vitest";
import type {GumballTransformDelta} from "../types/blueprint";
import {beginExactGumballV2} from "./exactGumballInteractionV2";
import type {ExactBatchSelectionV2} from "./exactBatchTargetsV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

const targets=[{kind:"entity",id:"box"},{kind:"entity",id:"line"}] as const;
const selection:ExactBatchSelectionV2={targets,bodies:[],curves:[]};
const view:KernelReadProjectionV2={documentId:"doc",revision:2,undoDepth:0,redoDepth:0,unavailable:[],caches:[]};
const destination=(n:number):ReturnType<Crypto["randomUUID"]>=>`00000000-0000-4000-8000-${String(n).padStart(12,"0")}`;
const delta:GumballTransformDelta={mode:"translate",translate:[1,2,3],rotateDeg:[0,0,0],scale:[1,1,1],pivot:[5,23,0]};

describe("exact Gumball native batches",()=>{
  function setup() {
    const commit=vi.fn(),reject=vi.fn();let live=true,i=0;
    return {commit,reject,stale:()=>{live=false;},
      arm:()=>beginExactGumballV2(selection,view,()=>live,commit,reject,()=>destination(++i))!};
  }
  it("commits one mixed world move only on release, never after the lease is revoked",()=>{
    const t=setup(), first=t.arm(), stale=t.arm();
    expect(t.commit).not.toHaveBeenCalled();
    expect(first(delta)).toBe(true);
    expect(first(delta)).toBe(false);
    t.stale();expect(stale(delta)).toBe(false);
    expect(t.commit.mock.calls).toEqual([[{type:"transform_batch",targets,transform:{kind:"move",world_displacement:{x:1,y:2,z:3}}}]]);
  });
  it("keeps rotation and scale in world space and makes one native copy batch with fresh destinations",()=>{
    const t=setup();
    expect(t.arm()({...delta,mode:"rotate",rotateDeg:[0,0,90]})).toBe(true);
    expect(t.commit.mock.calls[0][0]).toEqual({type:"transform_batch",targets,transform:
      {kind:"rotate",world_axis:{x:0,y:0,z:1},world_pivot:{x:5,y:23,z:0},quarter_turns:1}});
    expect(t.arm()({...delta,mode:"scale",scale:[2,3,4],copy:true})).toBe(true);
    expect(t.commit.mock.calls[1][0]).toEqual({type:"copy_batch",copies:targets.map((source,i)=>({source,
      destination:{kind:"entity",entity_id:destination(i+1),object_id:null}})),
      transform:{kind:"scale",world_pivot:{x:5,y:23,z:0},factors:{x:2,y:3,z:4}}});
  });
  it("rejects an uncertified rotation or off-axis/singular scale without calling Rust",()=>{
    const t=setup();
    for(const d of [{...delta,mode:"rotate",rotateDeg:[0,0,30]},
      {...delta,mode:"scale",scaleMatrix:[1,1,0,0,1,0,0,0,1]},
      {...delta,mode:"scale",scale:[-1,1,1]},{...delta,translate:[0,0,0]}] as GumballTransformDelta[]){
      expect(t.arm()(d)).toBe(false);
    }
    expect(t.commit).not.toHaveBeenCalled();
  });
});
