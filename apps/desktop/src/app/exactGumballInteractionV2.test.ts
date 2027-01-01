import {describe,it,expect,vi} from "vitest";
import type {GumballTransformDelta} from "../types/blueprint";
import {Euler,Object3D,Quaternion,Vector3} from "three";
import {buildGumballSnapshot,buildGumballTransformDelta} from "../viewport/gumball";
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
  it("routes explicit arbitrary angles and Alt-copy to native rotate_angle",()=>{
    const t=setup();
    expect(t.arm()({...delta,mode:"rotate",rotateDeg:[0,0,45]})).toBe(true);
    expect(t.commit.mock.calls[0][0]).toMatchObject({type:"transform_batch",targets,transform:{kind:"rotate_angle",world_axis:{x:0,y:0,z:1}}});
    expect(t.commit.mock.calls[0][0].transform.radians).toBeCloseTo(Math.PI/4,14);
    expect(t.arm()({...delta,mode:"rotate",rotateDeg:[0,0,-35],copy:true})).toBe(true);
    expect(t.commit.mock.calls[1][0]).toMatchObject({type:"copy_batch",transform:{kind:"rotate_angle",world_axis:{x:0,y:0,z:-1}}});
    expect(t.commit.mock.calls[1][0].transform.radians).toBeCloseTo(35*Math.PI/180,14);
  });
  it("does not quantize a user angle just below a quarter turn or guess malformed orientation",()=>{
    const t=setup();
    expect(t.arm()({...delta,mode:"rotate",rotateDeg:[0,0,89.999999999]})).toBe(true);
    expect(t.commit.mock.calls[0][0].transform.kind).toBe("rotate_angle");
    const d={...delta,mode:"rotate" as const,worldRotationQuaternion:[0,0,0,0] as const};
    expect(t.arm()(d)).toBe(false);expect(t.commit).toHaveBeenCalledTimes(1);
  });
  it("preserves the actual world quaternion at Euler near-singularity",()=>{
    const t=setup(),pivot=new Object3D();
    pivot.quaternion.setFromEuler(new Euler(.1,.2,.3));
    const snap=buildGumballSnapshot({mode:"rotate",pivot,pickedMeshes:[],pickedCurves:[]});
    const expected=new Quaternion().setFromEuler(new Euler(.37,Math.PI/2-1e-5,-.29,"ZYX"));
    pivot.quaternion.copy(expected).multiply(snap.startQuat);
    const d=buildGumballTransformDelta(snap,pivot,false)!;
    expect(t.arm()(d)).toBe(true);
    const tf=t.commit.mock.calls[0][0].transform;
    expect(tf.kind).toBe("rotate_angle");
    const a=tf.world_axis,actual=new Quaternion().setFromAxisAngle(new Vector3(a.x,a.y,a.z),tf.radians);
    expect(Math.abs(actual.dot(expected))).toBeCloseTo(1,14);
    expect(actual.x).toBeCloseTo(expected.x,13);expect(actual.y).toBeCloseTo(expected.y,13);
    expect(actual.z).toBeCloseTo(expected.z,13);expect(actual.w).toBeCloseTo(expected.w,13);
  });
  it("rejects a neutral or invalid rotation or off-axis/singular scale without calling Rust",()=>{
    const t=setup();
    for(const d of [{...delta,mode:"rotate",rotateDeg:[0,0,0]},
      {...delta,mode:"scale",scaleMatrix:[1,1,0,0,1,0,0,0,1]},
      {...delta,mode:"scale",scale:[-1,1,1]},{...delta,translate:[0,0,0]}] as GumballTransformDelta[]){
      expect(t.arm()(d)).toBe(false);
    }
    expect(t.commit).not.toHaveBeenCalled();
  });
  it("routes rotated-pivot 1D and 2D Gumball scales to scale_axis and scale_plane",()=>{
    const t=setup();
    const angle=30*Math.PI/180,c=Math.cos(angle),s=Math.sin(angle);
    const u=[c,s,0];
    const f1=2;
    const m1=[0,1,2].flatMap(i=>[0,1,2].map(j=>(i===j?1:0)+(f1-1)*u[i]*u[j]));
    expect(t.arm()({...delta,mode:"scale",scaleMatrix:m1})).toBe(true);
    const tf1=t.commit.mock.calls[0][0].transform;
    expect(tf1.kind).toBe("scale_axis");
    expect(tf1.factor).toBeCloseTo(2,12);
    expect(Math.abs(tf1.world_axis.x*u[0]+tf1.world_axis.y*u[1]+tf1.world_axis.z*u[2])).toBeCloseTo(1,12);

    const n=[0,s,c];
    const f2=1.5;
    const m2=[0,1,2].flatMap(i=>[0,1,2].map(j=>(i===j?f2:0)+(1-f2)*n[i]*n[j]));
    expect(t.arm()({...delta,mode:"scale",scaleMatrix:m2})).toBe(true);
    const tf2=t.commit.mock.calls[1][0].transform;
    expect(tf2.kind).toBe("scale_plane");
    expect(tf2.factor).toBeCloseTo(1.5,12);
    expect(Math.abs(tf2.world_normal.x*n[0]+tf2.world_normal.y*n[1]+tf2.world_normal.z*n[2])).toBeCloseTo(1,12);
  });
});


it("dispatches a complete 10000-root move and Alt-copy in one command each",()=>{
  const n=10000,large:ExactBatchSelectionV2={...selection,targets:Array.from({length:n},(_,i)=>({kind:"entity",id:"root-"+i}))};
  const commit=vi.fn(),reject=vi.fn();let i=0;
  const arm=()=>beginExactGumballV2(large,view,()=>true,commit,reject,()=>destination(++i))!;
  expect(arm()(delta)).toBe(true);expect(commit.mock.calls[0][0].targets).toHaveLength(n);
  expect(arm()({...delta,copy:true})).toBe(true);expect(commit.mock.calls[1][0].copies).toHaveLength(n);
  expect(commit).toHaveBeenCalledTimes(2);expect(reject).not.toHaveBeenCalled();
});
