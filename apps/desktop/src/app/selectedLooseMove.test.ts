import { expect,it,vi } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import { DocumentStore } from "./documentStore";
import { prepareSelectedMove } from "./selectedMoveReceipt";
import type { MeshTargetScope } from "./rhino/meshTargets";

const prompt="将选中对象沿 Z 轴移动 250 毫米";
function fixture() {
  const store=new DocumentStore<null>();
  const source=["a","b","c"].map((id,i)=>{
    const mesh=makeBox(2,1,3,{x:5*i,y:0,z:1.5});
    // Document history's JSON snapshot canonicalizes signed zero.
    const normals=mesh.normals.map(([x,y,z])=>[x||0,y||0,z||0] as [number,number,number]);
    return {...mesh,normals,name:"Same object",id,layer:"Default",roughness:0.15,
      vertexColors:mesh.positions.map(()=>[17,32,211] as [number,number,number])};
  });
  store.commit({sceneMeshes:source},()=>null,()=>{},"update");
  const state={
    meshIds:["b"],curveIds:[] as string[],unavailable:new Set<string>(),historyLinks:new Map<string,string>(),
    mixed:false,
    loose:{
      groups:[],previews:[],layers:[{name:"Default",color:[50,50,50]}],
    } as Pick<MeshTargetScope,"groups"|"previews"|"layers">,
  };
  const read=()=>state.mixed ? null : {
    ...state,session:store.session,revision:store.revision,
    scene:{blocks:[],blockInstances:[],sceneMeshes:store.getSnapshot().sceneMeshes,sceneCurves:[]},
  };
  const publish=vi.fn((patch:Pick<MeshTargetScope,"sceneMeshes">)=>
    store.commit(patch,()=>null,()=>{}));
  const prepare=(text=prompt)=>prepareSelectedMove(text,read,publish);
  return {store,state,source,read,publish,prepare};
}

it("previews and atomically moves only the selected middle same-name mesh, preserving all other buffers and one Undo",()=>{
  const {store,source,publish,prepare}=fixture();
  const revision=store.revision;
  const move=prepare()!;
  expect(move.kind).toBe("mesh");
  expect(move.preview).toBe("Z 0.25 m · (5 m, 0 m, 1.5 m) → (5 m, 0 m, 1.75 m)");
  expect(publish).not.toHaveBeenCalled();
  expect(store.getSnapshot().sceneMeshes).toBe(source);
  expect(store.revision).toBe(revision);
  expect(move.confirm()).toBe(true);
  expect(move.confirm()).toBe(false);
  expect(publish).toHaveBeenCalledTimes(1);
  const moved=store.getSnapshot().sceneMeshes;
  expect(moved[0]).toBe(source[0]);
  expect(moved[2]).toBe(source[2]);
  const b=source[1]!;
  const translated=(points:typeof b.positions)=>points.map(([x,y,z])=>[x,y,z+0.25]);
  expect(moved[1]).toEqual({...b,positions:translated(b.positions),edges:translated(b.edges)});
  expect(store.undo(()=>null,()=>{})).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toEqual(source);
  expect(store.undo(()=>null,()=>{})).toBe(false);
});

it.each(["no selection","two objects","duplicates","missing ID","curve","component",
  "hidden or locked","layer lock","layer hidden","missing layer","group","baked","preview","linked","block grammar"])(
  "does not prepare or publish an ordinary move with %s",kind=>{
    const {state,source,publish,prepare}=fixture();
    if(kind==="no selection") state.meshIds=[];
    if(kind==="two objects") state.meshIds=["a","b"];
    if(kind==="duplicates") state.meshIds=["b","b"];
    if(kind==="missing ID") state.meshIds=["absent"];
    if(kind==="curve") state.curveIds=["curve"];
    if(kind==="component") state.mixed=true;
    if(kind==="hidden or locked") state.unavailable.add("b");
    if(kind==="layer lock") state.loose.layers[0]!.layerLocked={meshIds:[],curveIds:[]};
    if(kind==="layer hidden") state.loose.layers[0]!.layerHidden={meshIds:[],curveIds:[]};
    if(kind==="missing layer") state.loose.layers=[];
    if(kind==="group") state.loose.groups=[{ids:["a","b"]}];
    if(kind==="baked") Object.assign(source[1]!,{bakeSource:{nodeId:"source",portId:"geometry",itemIndex:0,revision:1}});
    if(kind==="preview") state.loose.previews=[source[1]!];
    if(kind==="linked") state.historyLinks.set("a","b");
    expect(prepare(kind==="block grammar" ? "Move the selected block by 5 m along X" : prompt)).toBeNull();
    expect(publish).not.toHaveBeenCalled();
  },
);

it.each(["selection","same-ID repick","late lock","late group","late preview","undo","reopen","cancel","store refuses"])(
  "rejects a stale or refused mesh confirmation after %s",kind=>{
    const {state,store,publish,prepare}=fixture();
    if(kind==="undo") store.commit({},()=>null,()=>{});
    const move=prepare()!;
    const {sceneMeshes,sceneCurves}=store.getSnapshot();
    if(kind==="selection") state.meshIds=["c"];
    if(kind==="same-ID repick") state.meshIds=["b"];
    if(kind==="late lock") state.unavailable.add("b");
    if(kind==="late group") state.loose.groups=[{ids:["b"]}];
    if(kind==="late preview") state.loose.previews=[sceneMeshes[1]!];
    if(kind==="undo") expect(store.undo(()=>null,()=>{})).toBe(true);
    if(kind==="reopen") store.commit({exactRegistry:null,sceneMeshes,sceneCurves},()=>null,()=>{},"replace");
    if(kind==="cancel") move.cancel();
    if(kind==="store refuses") publish.mockReturnValueOnce(false);
    const revision=store.revision, before=store.getSnapshot();
    expect(move.confirm()).toBe(false);
    expect(move.confirm()).toBe(false);
    expect(publish).toHaveBeenCalledTimes(kind==="store refuses" ? 1 : 0);
    expect(store.revision).toBe(revision);
    expect(store.getSnapshot()).toBe(before);
  },
);

it("refuses a world shift too large to preserve existing local detail",()=>{
  const {prepare,publish}=fixture();
  expect(prepare("Move the selected object by 50000000000000000 m along X")).toBeNull();
  expect(publish).not.toHaveBeenCalled();
});
