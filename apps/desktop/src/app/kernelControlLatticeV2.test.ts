import {describe,expect,it,vi} from "vitest";
import {readNativeControlLatticeV2,registerNativeControlLatticeReadV2} from "./kernelControlLatticeV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
const xyz={x:1,y:0,z:0};
const view:KernelReadProjectionV2={
  documentId:"native",revision:7,undoDepth:2,redoDepth:0,unavailable:[],caches:[],
  curveCaches:[{entityId:"curve",representation:"nurbs_polyline",
    placement:{origin:xyz,x_axis:xyz,y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[[0,0,0],[1,2,0],[2,0,0]]}],
};
const row={entityId:"curve",kind:"curve",source:"stored_nurbs",editable:true,dimensions:[3],degree:[2],
  knots:[[0,0,0,1,1,1]],closed:false,
  controls:[{index:0,uIndex:0,position:[0,0,0],weight:1,greville:{parameter:[0],position:[0,0,0]}},
    {index:1,uIndex:1,position:[1,4,0],weight:2,greville:{parameter:[.5],position:[1,8/3,0]}},
    {index:2,uIndex:2,position:[2,0,0],weight:1,greville:{parameter:[1],position:[2,0,0]}}]};
const response=(revision=7)=>({kind:"reply" as const,output:JSON.stringify({ok:true,documentId:"native",revision,
  result:{op:"query_control_lattice",lattices:[row]}})});
describe("native control lattice passive reader",()=>{
  it("reads exact controls and Greville coordinates on demand rather than the display polyline",async()=>{
    const send=vi.fn(async(_input:string)=>response());
    registerNativeControlLatticeReadV2(view,send,()=>true);
    expect(send).not.toHaveBeenCalled();
    const result=await readNativeControlLatticeV2(view,["curve","curve","absent"],new AbortController().signal);
    expect(JSON.parse(send.mock.calls[0][0])).toEqual({protocolVersion:2,op:"query_control_lattice",documentId:"native",expectedRevision:7,entityIds:["curve"]});
    expect(result).toEqual([row]);
    expect(result[0].controls[1].position).not.toEqual(view.curveCaches![0].positions[1]);
    expect(result[0].controls[1].greville.position).not.toEqual(result[0].controls[1].position);
  });
  it("does not use a native reply after its view or cancellation has retired",async()=>{
    let current=true,finish!:(r:ReturnType<typeof response>)=>void;
    const pending=new Promise<ReturnType<typeof response>>(resolve=>{finish=resolve;});
    registerNativeControlLatticeReadV2(view,()=>pending,()=>current);
    const controller=new AbortController();
    const reading=readNativeControlLatticeV2(view,["curve"],controller.signal);
    current=false;controller.abort();finish(response());
    expect(await reading).toEqual([]);
    const send=vi.fn(async()=>response(6));
    registerNativeControlLatticeReadV2(view,send,()=>true);
    expect(await readNativeControlLatticeV2(view,["curve"],new AbortController().signal)).toEqual([]);
  });
});
