import {describe,it,expect,vi} from "vitest";
import type {BlueprintGraph,EvaluationResult,TriMeshData} from "../../types/blueprint";
import {BlueprintPreviewMoveSession} from "./blueprintPreviewMoveSession";
const graph:BlueprintGraph={name:"test",description:"",version:"1",nodes:[{id:"box",kind:"solid.box",params:{},position:[0,0]}],wires:[]};
const publication={};
const base={graph,publication,documentId:"doc",revision:1,layerVersion:1};
const receipt={graph,publication,source:{node:"box",port:"geometry"},kind:"native-body" as const,cardinality:"single" as const};
const result:EvaluationResult={meshes:[{id:"ephemeral",name:"Native preview",layer:"Default",color:[1,2,3],positions:[],normals:[],indices:[],edges:[]} as TriMeshData],curves:[],diagnostics:[],timings:[],total_duration_ms:1,freecad_sync_requested:false,exactBlueprint:{complete:true,pins:[{node:"move",port:"geometry",status:"ready"}],visuals:[{entityId:"ephemeral",node:"move",port:"geometry"}]}};
function fixture(mode:"linked"|"independent"="linked"){
  let live=base;
  const ports={read:()=>live,evaluate:vi.fn(async(_g:BlueprintGraph)=>result),show:vi.fn(async(_r:EvaluationResult|null)=>{}),linked:vi.fn(async(_base:typeof base,_graph:BlueprintGraph)=>true),independent:vi.fn(async()=>true)};
  return {ports,setLive:(v:typeof base)=>{live=v},session:new BlueprintPreviewMoveSession(ports,base,receipt,mode,{node:"move",wire:"input"})};
}
const delta={x:2,y:0,z:0};
describe("native Blueprint preview move transaction",()=>{
  it("evaluates, waits presentation, then writes one linked graph history",async()=>{
    const f=fixture();let shown!:()=>void;f.ports.show.mockImplementationOnce(()=>new Promise<void>(r=>shown=r));
    const updating=f.session.update(delta);const commit=f.session.confirm();await vi.waitFor(()=>expect(shown).toBeTypeOf("function"));
    expect(f.ports.linked).not.toHaveBeenCalled();shown();expect(await updating).toBe(true);expect(await commit).toBe(true);
    expect(f.ports.linked).toHaveBeenCalledTimes(1);expect(f.ports.independent).not.toHaveBeenCalled();expect(await f.session.confirm()).toBe(false);
    expect(graph.nodes).toHaveLength(1);
  });
  it("cancels while native evaluation is in flight without publishing either owner",async()=>{
    const f=fixture();let ready!:(r:EvaluationResult)=>void;f.ports.evaluate.mockImplementationOnce(()=>new Promise(r=>ready=r));
    const updating=f.session.update(delta);await vi.waitFor(()=>expect(ready).toBeTypeOf("function"));const commit=f.session.confirm();f.session.cancel();ready(result);
    expect(await updating).toBe(false);expect(await commit).toBe(false);expect(f.ports.linked).not.toHaveBeenCalled();expect(f.ports.independent).not.toHaveBeenCalled();
    expect(f.ports.show.mock.calls.every(([r])=>r===null)).toBe(true);
  });
  it("independent emits the exact temporary graph once, not a live graph write",async()=>{
    const f=fixture("independent"),original=JSON.stringify(graph);expect(await f.session.update(delta)).toBe(true);expect(await f.session.confirm()).toBe(true);
    expect(f.ports.independent).toHaveBeenCalledTimes(1);expect(f.ports.linked).not.toHaveBeenCalled();expect(JSON.stringify(graph)).toBe(original);
  });
  it("retires stale graph/publication or layer revisions after preview",async()=>{
    const f=fixture();expect(await f.session.update(delta)).toBe(true);f.setLive({...base,layerVersion:2});expect(await f.session.confirm()).toBe(false);expect(f.ports.linked).not.toHaveBeenCalled();
  });
  it("coalesces hover updates while the single-flight native worker is busy",async()=>{
    const f=fixture();let ready!:(r:EvaluationResult)=>void;
    f.ports.evaluate.mockImplementationOnce(()=>new Promise(r=>ready=r));
    const first=f.session.update(delta);await vi.waitFor(()=>expect(ready).toBeTypeOf("function"));
    const obsolete=f.session.update({x:3,y:0,z:0});const latest=f.session.update({x:4,y:0,z:0});
    expect(f.ports.evaluate).toHaveBeenCalledTimes(1);ready(result);
    expect(await first).toBe(false);expect(await obsolete).toBe(false);expect(await latest).toBe(true);
    expect(f.ports.evaluate).toHaveBeenCalledTimes(2);expect(await f.session.confirm()).toBe(true);
    expect(f.ports.linked.mock.calls[0]?.[1]?.nodes.find(n=>n.id==="move")?.params.offset).toEqual({kind:"Vec3",value:{x:4,y:0,z:0}});
  });
  it("does not stall new native evaluation behind a superseded undrawn frame",async()=>{
    const f=fixture();let retired!:()=>void;
    f.ports.show.mockImplementationOnce(()=>new Promise<void>(r=>retired=r));
    const old=f.session.update(delta);await vi.waitFor(()=>expect(retired).toBeTypeOf("function"));
    const latest=f.session.update({x:4,y:0,z:0});expect(await latest).toBe(true);
    expect(f.ports.evaluate).toHaveBeenCalledTimes(2);retired();expect(await old).toBe(false);
    expect(await f.session.confirm()).toBe(true);
  });
  it("reuses the native draw of the identical final click offset",async()=>{
    const f=fixture();expect(await f.session.update(delta)).toBe(true);
    expect(await f.session.update({...delta})).toBe(true);expect(await f.session.confirm()).toBe(true);
    expect(f.ports.evaluate).toHaveBeenCalledTimes(1);expect(f.ports.linked).toHaveBeenCalledTimes(1);
  });
  it("does not commit a failed or foreign native output",async()=>{
    const f=fixture();f.ports.evaluate.mockResolvedValueOnce({...result,exactBlueprint:{...result.exactBlueprint!,visuals:[]}});expect(await f.session.update(delta)).toBe(false);expect(await f.session.confirm()).toBe(false);expect(f.ports.linked).not.toHaveBeenCalled();
  });
});
