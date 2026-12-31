import {describe,expect,it,vi} from "vitest";
import {beginExactGumballExtrudeV2,canExactGumballExtrudeV2,exactGumballExtrudeAxisMaskV2,type ExactGumballExtrudePortsV2} from "./exactGumballExtrudeV2";
import type {ExactBatchSelectionV2} from "./exactBatchTargetsV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {M2Ghost} from "./m2ToolPortsV2";

const lease={documentId:"doc",revision:3};
const selection={targets:[{kind:"entity",id:"s"},{kind:"entity",id:"c1"},{kind:"entity",id:"c2"}],
  bodies:[{bodyId:"s",planarSheet:true}],curves:[{entityId:"c1"},{entityId:"c2"}]} as unknown as ExactBatchSelectionV2;
const view={...lease,caches:selection.bodies,curveCaches:selection.curves,pointCaches:[],documentGraph:{
  status:"ready",layers:[{id:"layer"}],objects:[],instances:[],groups:[],materials:[],definitions:[]}} as unknown as KernelReadProjectionV2;
const tick=()=>new Promise(resolve=>setTimeout(resolve,0));
function fixture(){
  let live=true,mint=0;
  const jobs:{command:unknown;resolve(ghost:M2Ghost|undefined):void;outputs:readonly {id:string}[]}[]=[];
  const ports:ExactGumballExtrudePortsV2={selection,view,lease,layer:"layer",current:()=>live,mintId:()=>`out-${++mint}`,mintObjectId:()=>`obj-${mint}`,
    peek:vi.fn((l,command,outputs)=>new Promise<M2Ghost|undefined>(resolve=>jobs.push({command,outputs,resolve}))),
    execute:vi.fn(async()=>({kind:"published"})),paint:vi.fn(),log:vi.fn()};
  const ghost=(i:number)=>({lease,bodies:jobs[i].outputs.map(({id})=>({bodyId:id})),curves:[],points:[]}) as unknown as M2Ghost;
  return {ports,jobs,ghost,retire:()=>{live=false;}};
}
describe("all-or-none native Gumball extrusion",()=>{
  it("requires native sheet evidence and refuses a mixed unsupported point or solid",()=>{
    expect(canExactGumballExtrudeV2(selection)).toBe(true);
    expect(canExactGumballExtrudeV2({...selection,bodies:[{bodyId:"s",planarSheet:false} as never]})).toBe(false);
    expect(canExactGumballExtrudeV2({...selection,points:[{entityId:"p"} as never]})).toBe(false);
    expect(canExactGumballExtrudeV2({...selection,targets:selection.targets.slice(0,1)})).toBe(false);
  });
  it("refuses a tangent sheet direction before reserving native output or previewing; other axes remain valid",async()=>{
    const f=fixture(),selected={...selection,bodies:[{bodyId:"s",planarSheet:true,planarSheetNormal:[0,0,1]} as const]} as unknown as ExactBatchSelectionV2;
    const ports={...f.ports,selection:selected,mintId:vi.fn(f.ports.mintId)};
    expect(exactGumballExtrudeAxisMaskV2(selected,[[1,0,0],[0,1,0],[0,0,1]])).toBe(4);
    expect(beginExactGumballExtrudeV2(ports,[1,0,0])).toBeUndefined();
    expect(ports.mintId).not.toHaveBeenCalled();
    expect(f.ports.peek).not.toHaveBeenCalled();
    expect(f.ports.execute).not.toHaveBeenCalled();
    const g=beginExactGumballExtrudeV2(ports,[0,0,1])!;
    g.hover(-2);await tick();
    expect(JSON.parse(JSON.stringify(f.jobs[0].command))).toMatchObject({world_displacement:{x:0,y:0,z:-2}});
    f.jobs[0].resolve(f.ghost(0));await tick();
    expect(g.commit(-2)).toBe(true);await tick();
    expect(f.ports.execute).toHaveBeenCalledOnce();
  });
  it("intersects admissible axes for every selected sheet, but preserves the unconstrained curve route",()=>{
    const selected={targets:[{kind:"entity",id:"s"},{kind:"entity",id:"t"}],bodies:[
      {bodyId:"s",planarSheet:true,planarSheetNormal:[0,0,1]},
      {bodyId:"t",planarSheet:true,planarSheetNormal:[1,0,0]}],curves:[]} as unknown as ExactBatchSelectionV2;
    expect(exactGumballExtrudeAxisMaskV2(selected,[[1,0,0],[0,1,0],[0,0,1]])).toBe(0);
    expect(exactGumballExtrudeAxisMaskV2(selected,[[Math.SQRT1_2,0,Math.SQRT1_2]])).toBe(1);
    const curves={...selection,bodies:[],targets:selection.targets.slice(1)};
    expect(exactGumballExtrudeAxisMaskV2(curves,[[1,0,0],[0,1,0],[0,0,1]])).toBe(7);
  });
  it("sends all outputs once, normalizes arbitrary signed axis, previews native ghosts and never changes selection",async()=>{
    const f=fixture(),g=beginExactGumballExtrudeV2(f.ports,[2,2,1])!;
    g.hover(-3);await tick();
    expect(f.jobs[0].command).toEqual({type:"extrude_sources_batch",layer:"layer",world_displacement:{x:-2,y:-2,z:-1},
      sources:[{source:{kind:"sheet",body:"s"},entity_id:"out-1",object_id:"obj-1"},
       {source:{kind:"curve",id:"c1"},entity_id:"out-2",object_id:"obj-2"},
       {source:{kind:"curve",id:"c2"},entity_id:"out-3",object_id:"obj-3"}]});
    f.jobs[0].resolve(f.ghost(0));await tick();
    expect(f.ports.paint).toHaveBeenLastCalledWith(f.ghost(0));
    expect(g.commit(-3)).toBe(true);expect(g.commit(-3)).toBe(false);await tick();
    expect(f.ports.execute).toHaveBeenCalledTimes(1);
    expect(f.ports.execute).toHaveBeenCalledWith(lease,f.jobs[0].command);
    expect(selection.targets.map(t=>t.id)).toEqual(["s","c1","c2"]);
  });
  it("coalesces pending ghosts, waits before commit, and clears old samples on cancel",async()=>{
    const f=fixture(),g=beginExactGumballExtrudeV2(f.ports,[0,1,0])!;
    g.hover(1);await tick();g.hover(-2);
    f.jobs[0].resolve(f.ghost(0));await tick();
    expect(f.ports.paint).not.toHaveBeenCalledWith(f.ghost(0));
    expect(f.jobs).toHaveLength(2);
    g.commit(-2);expect(f.ports.execute).not.toHaveBeenCalled();g.cancel();
    f.jobs[1].resolve(f.ghost(1));await tick();
    expect(f.ports.execute).not.toHaveBeenCalled();
    expect(f.ports.paint).toHaveBeenLastCalledWith(undefined);
  });
  it("does not write for stale selection or partial output receipt",async()=>{
    const f=fixture(),g=beginExactGumballExtrudeV2(f.ports,[0,0,1])!;
    g.hover(1);await tick();
    f.jobs[0].resolve({...f.ghost(0),bodies:f.ghost(0).bodies.slice(0,1)});await tick();
    expect(f.ports.paint).toHaveBeenLastCalledWith(undefined);
    f.retire();g.commit(1);await tick();expect(f.ports.execute).not.toHaveBeenCalled();
  });
  it("reports peek rejection reason live while dragging and clears it on success or cancel",async()=>{
    const f=fixture();
    const statuses:Array<string|null>=[];
    const g=beginExactGumballExtrudeV2({...f.ports,lastPeekError:()=>"profile folds back on itself",onPeekStatus:m=>statuses.push(m)},[1,0,0])!;
    g.hover(2);await tick();
    f.jobs[0].resolve(undefined);await tick();
    expect(statuses).toContain("profile folds back on itself");
    g.hover(3);await tick();
    f.jobs[1].resolve(f.ghost(1));await tick();
    expect(statuses[statuses.length-1]).toBeNull();
    g.cancel();
    expect(statuses[statuses.length-1]).toBeNull();
  });
});
