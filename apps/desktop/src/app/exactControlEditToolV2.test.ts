import {describe,expect,it,vi} from "vitest";
import {createExactControlEditToolV2} from "./exactControlEditToolV2";
import type {NativeControlLatticeV2} from "./kernelControlLatticeV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {M2Ghost,M2SetPtPeekV2} from "./m2ToolPortsV2";
import type {PreviewFrameV2} from "./splitResultPreviewV2";
import {m2PreviewIds,m2PreviewPlan,m2PreviewRows} from "./m2PreviewV2";
import {createSetPtMemoryV2} from "./exactSetPtToolV2";
import {resolveCommandInput} from "../rhino/commands";
import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./commands/dispatch/runParsedCommandV2";
import {routeViewTools,type ViewToolsPorts} from "./commands/dispatch/viewToolCommands";

const view:KernelReadProjectionV2={documentId:"native",revision:3,caches:[],unavailable:[],undoDepth:3,redoDepth:0};
const row:NativeControlLatticeV2={entityId:"curve",kind:"curve",dimensions:[4],degree:[2],knots:[[0,0,0,.5,1,1,1]],source:"stored_nurbs",editable:true,
  controls:[0,1,2,3].map(i=>({index:i,uIndex:i,position:[i,.23,i===1?1:0],weight:i===1?.75:1,greville:{parameter:[i/3],position:[i,.23,i===1?.4:0]}}))};
const settle=async()=>{for(let i=0;i<12;i++)await Promise.resolve();};
function fixture(targets:readonly {entity:string;face?:string}[]=[{entity:"curve"}],lattices=[row],autoDraw=true,memory=createSetPtMemoryV2(),initialView=view,peekSetPt?:M2SetPtPeekV2){
  let current=initialView,session:InteractiveSessionState|null=null;
  const ports={view:()=>current,targets:()=>targets,read:vi.fn(async()=>lattices),peekSetPt,
    peek:vi.fn(async (lease:KernelReadProjectionV2,_command:unknown):Promise<M2Ghost|undefined>=>({lease,bodies:[],curves:[{
      entityId:"curve",representation:"nurbs_polyline",positions:[[0,0,0],[1,1,0]],
      placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    }],points:[]})),
    execute:vi.fn(async(_lease:KernelReadProjectionV2,_command:unknown)=>({kind:"published"})),
    changed:vi.fn(),paint:vi.fn((frame:(M2Ghost&PreviewFrameV2)|undefined)=>{if(autoDraw)frame?.rendered?.();}),
    report:vi.fn(),session:()=>session,setSession:(s:InteractiveSessionState|null)=>{session=s;}};
  const tool=createExactControlEditToolV2(ports,memory);
  const ownCommit=()=>ports.execute.mockImplementation(async()=>{current={...current,revision:current.revision+1};return {kind:"published"};});
  return {tool,ports,ownCommit,select:(a:typeof targets)=>{targets=a;tool.refresh();},advance:()=>{current={...initialView,revision:4};tool.refresh();}};
}
const brepCache={bodyId:"box",placement:{origin:{x:10,y:20,z:30},x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0},normal:{x:0,y:0,z:1}},
  topologyVertices:[{id:"opaque-vertex-a",position:[0,0,0] as const},{id:"opaque-vertex-b",position:[2,0,0] as const},
    {id:"opaque-vertex-c",position:[2,3,5] as const}],positions:[[99,99,99] as const],normals:[[0,0,1] as const],indices:[],edges:[],triangleFaceIds:[],edgeSegmentIds:[]};
const brepView:KernelReadProjectionV2={...view,caches:[brepCache]};
describe("PointsOn native B-Rep vertices",()=>{
  it("exposes local topology IDs transformed to world coordinates, not tessellation, and commits the selected vertices atomically",async()=>{
    const f=fixture([{entity:"box"}],[],false,createSetPtMemoryV2(),brepView);
    f.ports.peek.mockImplementation(async lease=>({lease,bodies:[brepCache],curves:[],points:[]}));
    f.tool.start("PointsOn","","mm");await settle();const b=f.tool.binding()!;
    expect(b.grips.map(g=>g.position)).toEqual([[10,20,30],[10,22,30],[7,22,35]]);
    expect(b.grips.every(g=>!g.links)).toBe(true);
    b.select([b.grips[0].key,b.grips[1].key],"replace");
    const drag=b.begin(b.grips[0].key)!;drag.hover([.1,0,0]);await settle();drag.finish([.25,0,0]);await settle();
    const command={type:"transform_subobjects",targets:[{kind:"vertex",body:"box",vertex:"opaque-vertex-a"},{kind:"vertex",body:"box",vertex:"opaque-vertex-b"}],transform:{kind:"move",world_displacement:{x:.25,y:0,z:0}}};
    expect(f.ports.peek.mock.lastCall?.[1]).toEqual(command);expect(f.ports.execute).not.toHaveBeenCalled();
    f.ports.paint.mock.lastCall?.[0]?.rendered?.();await settle();expect(f.ports.execute).toHaveBeenCalledOnce();expect(f.ports.execute).toHaveBeenCalledWith(brepView,command);
  });
  it("typed native move rejects unsupported geometry without write; PointsOff and an external revision retire selection",async()=>{
    const f=fixture([{entity:"box"}],[],true,createSetPtMemoryV2(),brepView);
    f.ports.peek.mockResolvedValue(undefined);f.tool.start("PointsOn","","mm");await settle();const b=f.tool.binding()!;
    b.select([b.grips[2].key],"replace");f.tool.text("Delta=100mm,0,0");await settle();f.tool.finish();await settle();
    expect(f.ports.peek.mock.lastCall?.[1]).toMatchObject({type:"transform_subobjects",targets:[{vertex:"opaque-vertex-c"}],transform:{kind:"move",world_displacement:{x:expect.closeTo(.1),y:0,z:0}}});
    expect(f.ports.execute).not.toHaveBeenCalled();expect(f.ports.report).toHaveBeenLastCalledWith("info",expect.stringContaining("Geometry remains unchanged"));
    f.tool.start("PointsOff","","mm");expect(f.tool.binding()).toBeUndefined();expect(b.current()).toBe(false);
    f.tool.start("PointsOn","","mm");await settle();const next=f.tool.binding()!;f.advance();expect(next.current()).toBe(false);expect(f.tool.binding()).toBeUndefined();
  });
  it("drops the old grip selection when switching objects and retains native vertex IDs after a confirmed own revision",async()=>{
    const f=fixture([{entity:"box"}],[],true,createSetPtMemoryV2(),brepView);
    f.ports.peek.mockImplementation(async lease=>({lease,bodies:[brepCache],curves:[],points:[]}));
    f.ownCommit();f.tool.start("PointsOn","","m");await settle();const first=f.tool.binding()!;
    const key=first.grips[1].key;first.begin(key)!.finish([0,0,.5]);await settle();
    const next=f.tool.binding()!;expect(first.current()).toBe(false);expect(next.selected).toEqual([key]);expect(next.view.revision).toBe(4);
    f.select([{entity:"other"}]);await settle();expect(next.current()).toBe(false);expect(f.tool.binding()).toBeUndefined();
    f.select([{entity:"box"}]);await settle();expect(f.tool.binding()?.selected).toEqual([]);
  });
  it("keeps genuine editable single-sheet poles instead of duplicate topology vertices and excludes SubD cages",async()=>{
    const sheet:NativeControlLatticeV2={...row,entityId:"box",faceId:"surface",kind:"surface",dimensions:[2,2],degree:[1,1],knots:[[0,0,1,1],[0,0,1,1]],controls:row.controls.map((p,i)=>({...p,uIndex:i>>1,vIndex:i%2}))};
    const f=fixture([{entity:"box"}],[sheet],true,createSetPtMemoryV2(),brepView);f.tool.start("PointsOn","","m");await settle();expect(f.tool.binding()?.grips).toHaveLength(4);
    const g=fixture([{entity:"box"}],[],true,createSetPtMemoryV2(),{...brepView,caches:[{...brepCache,bodyClass:"subd"}]});g.tool.start("PointsOn","","m");await settle();expect(g.tool.binding()).toBeUndefined();
  });
});
describe("native control edit workflow",()=>{
  it("shows authored poles, numeric units and commits one atomic native grip batch",async()=>{
    const {tool,ports}=fixture();
    tool.start("PointsOn","","mm");await settle();
    const b=tool.binding()!;
    expect(b.grips).toHaveLength(4);
    expect(b.grips[1].position).toEqual([1,.23,1]);
    b.select([b.grips[0].key],"replace");b.select([b.grips[1].key],"add");
    tool.text("Delta=100mm,200mm,300mm");await settle();
    expect(ports.execute).not.toHaveBeenCalled();
    expect(ports.peek.mock.calls[0][1]).toEqual({type:"control_edit",edits:[{target:{entity:"curve"},action:{operation:"move",edit_points:false,points:[{index:0,point:{x:.1,y:expect.closeTo(.43),z:.3}},{index:1,point:{x:1.1,y:expect.closeTo(.43),z:1.3}}]}}]});
    tool.finish();await settle();expect(ports.execute).toHaveBeenCalledTimes(1);
  });
  it("postselects and displays actual evaluated edit points; coalesces drag preview and commits final delta",async()=>{
    const {tool,ports,select}=fixture([]);
    tool.start("EditPtOn","","m");expect(tool.binding()).toBeUndefined();
    select([{entity:"curve"}]);await settle();
    const b=tool.binding()!,g=b.grips[1];expect(g.position).toEqual([1,.23,.4]);
    const drag=b.begin(g.key)!;drag.hover([.1,0,0]);drag.hover([.2,0,0]);drag.finish([.3,0,0]);await settle();
    expect(ports.execute).toHaveBeenCalledTimes(1);
    expect(ports.execute.mock.calls[0][1]).toMatchObject({edits:[{action:{operation:"move",edit_points:true,points:[{index:1,point:{x:1.3,y:.23,z:.4}}]}}]});
  });
  it("writes once only after the actual pointer-up frame has drawn, not an earlier hover frame",async()=>{
    const {tool,ports}=fixture(undefined,undefined,false);tool.start("PointsOn","","m");await settle();
    const b=tool.binding()!,drag=b.begin(b.grips[1].key)!;
    drag.hover([.1,0,0]);await settle();const hover=ports.paint.mock.lastCall![0]!;hover.rendered!();
    drag.finish([.3,0,0]);drag.finish([.3,0,0]);await settle();
    const release=ports.paint.mock.lastCall![0]!;expect(release).not.toBe(hover);
    hover.rendered!();await settle();expect(ports.execute).not.toHaveBeenCalled();
    release.rendered!();await settle();expect(ports.execute).toHaveBeenCalledOnce();
    expect(ports.execute.mock.calls[0][1]).toEqual(ports.peek.mock.lastCall![1]);
    expect(ports.execute.mock.calls[0][1]).toMatchObject({edits:[{action:{points:[{index:1,point:{x:1.3,y:.23,z:1}}]}}]});
  });
  it("reuses an already drawn unchanged pointer-up preview without a second peek or draw",async()=>{
    const {tool,ports}=fixture(undefined,undefined,false);tool.start("PointsOn","","m");await settle();
    const b=tool.binding()!,drag=b.begin(b.grips[1].key)!;
    drag.hover([.2,0,0]);await settle();ports.paint.mock.lastCall![0]!.rendered!();
    drag.finish([.2,0,0]);await settle();
    expect(ports.peek).toHaveBeenCalledOnce();expect(ports.execute).toHaveBeenCalledOnce();
    expect(ports.paint.mock.calls.filter(([frame])=>frame)).toHaveLength(1);
  });
  it("applies one Enter after a certified offscreen preview has a real draw opportunity",async()=>{
    const {tool,ports}=fixture(undefined,undefined,false);tool.start("PointsOn","","m");await settle();
    const b=tool.binding()!;b.select([b.grips[1].key],"replace");
    tool.text("Delta=0.2,0,0");await settle();ports.paint.mock.lastCall![0]!.frameUnavailable!();
    ports.session()?.exactDocumentFinish?.();await settle();
    const confirm=ports.paint.mock.lastCall![0]!;
    expect(ports.execute).not.toHaveBeenCalled();
    confirm.frameUnavailable!();await settle();
    expect(ports.execute).toHaveBeenCalledOnce();
    expect(ports.execute.mock.lastCall![1]).toEqual(ports.peek.mock.lastCall![1]);
  });
  it("cancels an undrawn pointer-up preview on Escape without writing or blocking the next grip session",async()=>{
    const {tool,ports}=fixture(undefined,undefined,false);tool.start("PointsOn","","m");await settle();
    const b=tool.binding()!;b.begin(b.grips[1].key)!.finish([.3,0,0]);await settle();
    const frame=ports.paint.mock.lastCall![0]!;
    ports.session()?.exactDocumentCancel?.();await settle();frame.frameUnavailable!();frame.rendered!();await settle();
    expect(ports.execute).not.toHaveBeenCalled();expect(ports.paint).toHaveBeenLastCalledWith(undefined);
    tool.start("PointsOn","","m");await settle();const next=tool.binding()!;
    next.begin(next.grips[2].key)!.finish([0,0,.2]);await settle();ports.paint.mock.lastCall![0]!.rendered!();
    await settle();expect(ports.execute).toHaveBeenCalledOnce();
  });
  it("inserts an interior normalized parameter and removes an actual selected native index",async()=>{
    const f=fixture();f.tool.start("InsertControlPoint","Parameter=0.35","m");await settle();
    expect(f.ports.peek.mock.calls[0][1]).toMatchObject({edits:[{action:{operation:"insert",direction:"u",parameter:.35}}]});
    f.tool.finish();await settle();expect(f.ports.execute).toHaveBeenCalledOnce();
    const g=fixture();g.tool.start("RemoveControlPoint","","m");await settle();
    const b=g.tool.binding()!;b.select([b.grips[2].key],"replace");await settle();g.tool.finish();await settle();
    expect(g.ports.execute.mock.calls[0][1]).toMatchObject({edits:[{action:{operation:"remove",direction:"u",index:2}}]});
  });
  it("postselects a curve, previews two real target positions and publishes the last drawn point once",async()=>{
    const {tool,ports,select}=fixture([],undefined,false);
    tool.start("InsertControlPoint","","m");
    expect(ports.session()?.exactTransformPostSelect?.()).toBe(true);
    select([{entity:"curve"}]);await settle();
    const capture=ports.session()!.exactCurveConstruction!;
    expect(ports.session()!.options.Direction).toBeUndefined();
    expect(tool.binding()?.pickingTarget?.()).toBe(true);
    capture.hover?.([1.761,0.53,0.17]);await settle();
    const old=ports.paint.mock.lastCall![0]!;old.rendered!();
    expect(ports.peek.mock.lastCall![1]).toEqual({type:"control_edit",edits:[{target:{entity:"curve"},
      action:{operation:"insert_picked",direction:"u",point:{x:1.761,y:0.53,z:0.17}}}]});
    capture.point([1.899,0.61,0.22]);await settle();
    const final=ports.paint.mock.lastCall![0]!;expect(final).not.toBe(old);
    capture.hover?.([2.799,0.82,0.26]);
    ports.session()!.exactDocumentFinish?.();await settle();
    expect(ports.execute).not.toHaveBeenCalled();
    final.rendered!();await settle();
    expect(ports.execute).toHaveBeenCalledOnce();
    expect(ports.execute.mock.lastCall![1]).toEqual({type:"control_edit",edits:[{target:{entity:"curve"},
      action:{operation:"insert_picked",direction:"u",point:{x:1.899,y:0.61,z:0.22}}}]});
  });
  it("uses a real typed point with document units on the named native V face and cancels without writing",async()=>{
    const surface:NativeControlLatticeV2={...row,entityId:"sheet",faceId:"named",kind:"surface",dimensions:[2,2],degree:[1,1],
      knots:[[0,0,1,1],[0,0,1,1]],controls:row.controls.map((p,i)=>({...p,uIndex:Math.floor(i/2),vIndex:i%2}))};
    const {tool,ports}=fixture([{entity:"sheet",face:"named"}],[surface]);
    tool.start("InsertControlPoint","Direction=V 600mm,750,300","mm");await settle();
    expect(ports.peek.mock.lastCall![1]).toEqual({type:"control_edit",edits:[{target:{entity:"sheet",face:"named"},
      action:{operation:"insert_picked",direction:"v",point:{x:.6,y:.75,z:.3}}}]});
    ports.session()!.exactDocumentCancel?.();await settle();
    expect(ports.paint).toHaveBeenLastCalledWith(undefined);
    expect(ports.execute).not.toHaveBeenCalled();
  });
  it("uses one U/V row index on the real native surface face",async()=>{
    const surface:NativeControlLatticeV2={...row,entityId:"surface",faceId:"face-1",kind:"surface",dimensions:[2,3],degree:[1,1],knots:[[0,0,1,1],[0,0,.5,1,1]],controls:Array.from({length:6},(_,i)=>({index:i,uIndex:Math.floor(i/3),vIndex:i%3,weight:1,position:[Math.floor(i/3),i%3,0],greville:{parameter:[Math.floor(i/3),(i%3)/2],position:[Math.floor(i/3),i%3,0]}}))};
    const {tool,ports}=fixture([{entity:"surface",face:"face-1"}],[surface]);
    tool.start("RemoveControlPoint","Direction=V","m");await settle();const b=tool.binding()!;
    b.select([b.grips[4].key],"replace");await settle();tool.finish();await settle();
    expect(ports.execute.mock.calls[0][1]).toMatchObject({edits:[{target:{entity:"surface",face:"face-1"},action:{operation:"remove",direction:"v",index:1}}]});
  });
  it("sets native x-fast cage tensor indexing; only chosen vertex offset changes",async()=>{
    const {tool,ports}=fixture();
    tool.start("CageEdit","Counts=3,2,2","m");await settle();const b=tool.binding()!;
    expect(b.grips).toHaveLength(12);
    expect(b.grips[1].position[0]).toBeCloseTo(1.5);
    const d=b.begin("cage:1")!;d.finish([0,0,.5]);await settle();
    const command=ports.execute.mock.calls[0][1] as {edits:{action:{offsets:{z:number}[]}}[]};
    expect(command.edits[0].action.offsets.map(p=>p.z)).toEqual([0,.5,0,0,0,0,0,0,0,0,0,0]);
  });
  it("retains selected indices only after its own new native revision and permits a second drag",async()=>{
    const f=fixture();f.ownCommit();f.tool.start("PointsOn","","m");await settle();
    const b=f.tool.binding()!,key=b.grips[1].key;b.begin(key)!.finish([.2,0,0]);await settle();
    expect(b.current()).toBe(false);const next=f.tool.binding()!;
    expect(next.view.revision).toBe(4);expect(next.selected).toEqual([key]);
    next.begin(key)!.finish([0,.2,0]);await settle();expect(f.ports.execute).toHaveBeenCalledTimes(2);
  });
  it("rotates and scales selected poles about their common centre through the native preview",async()=>{
    const f=fixture();f.tool.start("PointsOn","","m");await settle();const b=f.tool.binding()!;
    b.select([b.grips[0].key,b.grips[2].key],"replace");
    expect(f.tool.text("Rotate=90")).toBe(true);await settle();
    const rotate=f.ports.peek.mock.calls[0][1] as {edits:{action:{points:{point:{x:number;y:number}}[]}}[]};
    expect(rotate.edits[0].action.points[0].point).toMatchObject({x:expect.closeTo(1),y:expect.closeTo(-.77)});
    expect(f.tool.text("Scale 2")).toBe(true);await settle();
    const scale=f.ports.peek.mock.calls[1][1];
    expect(scale).toMatchObject({edits:[{action:{points:[{point:{x:-1}},{point:{x:3}}]}}]});
    f.tool.finish();await settle();expect(f.ports.execute).toHaveBeenCalledOnce();expect(f.ports.execute.mock.calls[0][1]).toEqual(scale);
  });
  it("publishes real command-bar option capsules that route their clicks and text into the native draft",async()=>{
    const surface:NativeControlLatticeV2={...row,entityId:"sheet",faceId:"native",kind:"surface",dimensions:[2,2],degree:[1,1],
      knots:[[0,0,1,1],[0,0,1,1]],controls:row.controls.map((p,i)=>({...p,uIndex:Math.floor(i/2),vIndex:i%2}))};
    const f=fixture([{entity:"sheet",face:"native"}],[surface]);f.tool.start("InsertControlPoint","","m");await settle();
    const first=f.ports.session()!;expect(first.options).toMatchObject({Direction:"U",Parameter:"0.5"});
    expect(first.exactDocumentText?.("Direction")).toBe(true);const second=f.ports.session()!;
    expect(second.options.Direction).toBe("V");expect(first.exactDocumentText?.("Parameter=0.8")).toBe(false);
    second.exactDocumentText?.("Parameter=0.35");await settle();
    expect(f.ports.session()?.options.Parameter).toBe("0.35");
    f.ports.session()?.exactDocumentFinish?.();await settle();expect(f.ports.execute).toHaveBeenCalledOnce();
    const g=fixture();g.tool.start("CageEdit","","m");await settle();const cage=g.ports.session()!;
    expect(cage.options).toMatchObject({UCount:"2",VCount:"2",WCount:"2"});cage.exactDocumentText?.("UCount=3");
    expect(g.ports.session()?.options.UCount).toBe("3");expect(g.tool.binding()?.grips).toHaveLength(12);
    g.ports.session()?.exactDocumentCancel?.();expect(g.ports.session()).toBeNull();expect(g.ports.execute).not.toHaveBeenCalled();
  });
  it("retiring a grip or changing native revision cannot publish",async()=>{
    const {tool,ports,advance}=fixture();tool.start("PointsOn","","m");await settle();
    const b=tool.binding()!,drag=b.begin(b.grips[1].key)!;drag.hover([1,0,0]);advance();
    drag.finish([1,0,0]);await settle();expect(ports.execute).not.toHaveBeenCalled();expect(tool.binding()).toBeUndefined();
  });
  it("F10 SetPt sends canonical selected indices on each curve with the real captured plane and writes after one actual draw",async()=>{
    const loop:NativeControlLatticeV2={...row,entityId:"loop",closed:true,controls:row.controls.map(p=>({...p,
      ...(p.index===0?{aliases:[3]}:p.index===3?{aliases:[0],position:row.controls[0].position}:{})}))};
    const f=fixture([{entity:"curve"},{entity:"loop"}],[row,loop],false);
    const frame={origin:{x:0,y:1,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}};
    const top={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
    let active=top;
    const readFrame=vi.fn(()=>active);
    f.tool.start("PointsOn","","mm",top.normal,readFrame);await settle();
    const b=f.tool.binding()!;
    expect(b.grips.filter(v=>v.entityId==="loop")).toHaveLength(3);
    b.select([b.grips[1].key,b.grips[4].key],"replace");
    active=frame;
    expect(readFrame).not.toHaveBeenCalled();
    f.ports.session()?.exactDocumentText?.("SetPt AlignToCPlane SetX=Yes 4000,5000,6000");
    await settle();
    const cmd={type:"curve_edit",edits:[
      {operation:"set_curve_control_coordinates",curve:"curve",indices:[1],axes:[true,false,true],world_point:{x:4,y:5,z:6},frame},
      {operation:"set_curve_control_coordinates",curve:"loop",indices:[0],axes:[true,false,true],world_point:{x:4,y:5,z:6},frame},
    ]};
    expect(f.ports.session()?.commandName).toBe("SetPt");expect(f.ports.peek.mock.lastCall?.[1]).toEqual(cmd);
    const plan=m2PreviewPlan(cmd)!,ids=m2PreviewIds(plan,{upserted:["curve"],removed:[]})!;
    expect(ids).toEqual(["curve"]);expect(m2PreviewRows(plan,ids,[{entityId:"curve",display:{kind:"curve",status:"ready"}}])).toBe(true);
    active=top; // A later view switch must not retarget an already-previewed draft.
    f.ports.session()?.exactCurveConstruction?.text("");await settle();expect(f.ports.execute).not.toHaveBeenCalled();
    f.ports.paint.mock.lastCall![0]!.rendered!();await settle();expect(f.ports.execute.mock.calls).toEqual([[view,cmd]]);
    expect(readFrame).toHaveBeenCalledTimes(1);
  });
  it("uses one native SetPt action after a real offscreen frame opportunity and permits Escape without writes",async()=>{
    const a=fixture(undefined,undefined,false);a.tool.start("PointsOn","","m");await settle();
    const b=a.tool.binding()!;b.select([b.grips[1].key],"replace");
    a.tool.text("SetPt 0,0,3");await settle();a.tool.finish();await settle();
    a.ports.paint.mock.lastCall![0]!.frameUnavailable!();await settle();
    expect(a.ports.execute).toHaveBeenCalledOnce();
    const f=fixture(undefined,undefined,false);f.tool.start("PointsOn","","m");await settle();
    const g=f.tool.binding()!;g.select([g.grips[2].key],"replace");
    f.tool.text("SetPt 0,0,3");await settle();f.tool.finish();await settle();
    const painted=f.ports.paint.mock.lastCall![0]!;
    f.ports.session()?.exactDocumentCancel?.();painted.rendered!();await settle();
    expect(f.ports.execute).not.toHaveBeenCalled();expect(f.ports.session()?.commandName).toBe("PointsOn");
    expect(f.tool.binding()?.selected).toEqual([g.grips[2].key]);
  });
  it("keeps the exact standalone point receipts and authored index together until one mixed SetPt write",async()=>{
    const f=fixture(undefined,undefined,false);
    const moving={kind:"point" as const,entityId:"moving",documentId:view.documentId,revision:view.revision};
    const stationary={...moving,entityId:"stationary"};
    f.tool.start("PointsOn","","m",undefined,undefined,()=>[moving,stationary]);await settle();
    const g=f.tool.binding()!;g.select([g.grips[1].key],"replace");
    f.tool.text("SetPt 0,0,4");await settle();
    const cmd={type:"control_edit",edits:[["curve",[1]],["moving",[]],["stationary",[]]].map(([entity,indices])=>({
      target:{entity},action:{operation:"set_coordinates",indices,axes:[false,false,true],world_point:{x:0,y:0,z:4}},
    }))};
    expect(f.ports.peek.mock.lastCall?.[1]).toEqual(cmd);
    const plan=m2PreviewPlan(cmd)!,ids=m2PreviewIds(plan,{upserted:["curve","moving"],removed:[]})!;
    const curve={entityId:"curve",display:{kind:"curve",status:"ready"}};
    const point={entityId:"moving",display:{kind:"point",status:"ready"}};
    expect(ids).toEqual(["curve","moving"]);
    expect(m2PreviewRows(plan,ids,[point,curve])).toBe(true);
    f.ports.session()?.exactCurveConstruction?.text("");await settle();
    expect(f.ports.execute).not.toHaveBeenCalled();
    f.ports.paint.mock.lastCall![0]!.rendered!();await settle();
    expect(f.ports.execute.mock.calls).toEqual([[view,cmd]]);
  });
  it("groups one authored surface face, one curve and independent points in a current CPlane SetPt",async()=>{
    const sheet:NativeControlLatticeV2={...row,kind:"surface",entityId:"sheet",faceId:"patch",dimensions:[2,2],
      degree:[1,1],knots:[[0,0,1,1],[0,0,1,1]],controls:row.controls.map((p,i)=>({...p,uIndex:i>>1,vIndex:i%2}))};
    const front={origin:{x:1,y:2,z:3},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}};
    const f=fixture([{entity:"curve"},{entity:"sheet"}],[row,sheet],false);
    const datum={kind:"point" as const,entityId:"datum",documentId:view.documentId,revision:view.revision};
    const chart=vi.fn(()=>front);
    f.tool.start("PointsOn","","m",undefined,chart,()=>[datum]);await settle();
    const b=f.tool.binding()!;
    b.select([b.grips[1].key,b.grips[6].key],"replace");
    expect(chart).not.toHaveBeenCalled();
    f.tool.text("SetPt AlignTo=CPlane 0,0,0.5");await settle();
    expect(chart).toHaveBeenCalledOnce();
    const cmd=f.ports.peek.mock.lastCall?.[1];
    expect(cmd).toEqual({type:"control_edit",edits:[
      {target:{entity:"curve"},indices:[1]},{target:{entity:"sheet",face:"patch"},indices:[2]},
      {target:{entity:"datum"},indices:[]},
    ].map(({target,indices})=>({target,action:{operation:"set_coordinates",indices,
      axes:[false,false,true],world_point:{x:0,y:0,z:0.5},frame:front}}))});
    const plan=m2PreviewPlan(cmd as Parameters<typeof m2PreviewPlan>[0])!;
    const ids=m2PreviewIds(plan,{upserted:["sheet","curve","datum"],removed:[]})!;
    expect(m2PreviewRows(plan,ids,[["sheet","body"],["curve","curve"],["datum","point"]]
      .map(([entityId,kind])=>({entityId,display:{kind,status:"ready"}})))).toBe(true);
    f.ports.session()?.exactCurveConstruction?.text("");await settle();
    expect(f.ports.execute).not.toHaveBeenCalled();
    f.ports.paint.mock.lastCall![0]!.rendered!();await settle();
    expect(f.ports.execute.mock.calls).toEqual([[view,cmd]]);
  });
  it("recalls the shared accepted options and hands F10 target clicks to the native point picker",async()=>{
    const memory=createSetPtMemoryV2();
    memory.accept({axes:[true,false,false],alignTo:"cplane"});
    const f=fixture(undefined,undefined,false,memory);
    f.tool.start("PointsOn","","m");await settle();
    const b=f.tool.binding()!;
    b.select([b.grips[1].key],"replace");
    expect(b.pickingTarget?.()).toBe(false);
    f.tool.text("SetPt");await settle();
    expect(f.ports.session()?.options).toMatchObject({SetX:"Yes",SetZ:"No",AlignToCPlane:"Yes"});
    expect(b.pickingTarget?.()).toBe(true);
    const mode=f.ports.session()!,target=mode.exactCurveConstruction!;
    target.hover?.([4,5,6]);await settle();
    target.hover?.([7,8,9]);await settle();
    expect(f.ports.session()).toBe(mode);
    expect(f.ports.peek.mock.lastCall?.[1]).toMatchObject({edits:[{indices:[1],world_point:{x:7,y:8,z:9}}]});
    expect(f.ports.execute).not.toHaveBeenCalled();
    target.point([7,8,9]);await settle();
    expect(f.ports.execute).not.toHaveBeenCalled();
    f.ports.paint.mock.lastCall?.[0]?.rendered?.();await settle();
    expect(f.ports.execute).toHaveBeenCalledOnce();
    expect(f.ports.execute.mock.lastCall?.[1]).toMatchObject({edits:[{
      indices:[1],axes:[true,false,false],world_point:{x:7,y:8,z:9},
    }]});
  });
  it("uses the current construction-plane normal when rotating selected F10 points",async()=>{
    const top={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
    const front={...top,y_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}};
    const f=fixture(undefined,undefined,false);
    let current=top;
    f.tool.start("PointsOn","","m",top.normal,()=>current);await settle();
    const b=f.tool.binding()!;
    b.select([b.grips[0].key,b.grips[1].key],"replace");
    current=front;
    f.tool.text("Rotate=90");await settle();
    const command=f.ports.peek.mock.lastCall?.[1];
    expect(command).toMatchObject({edits:[{target:{entity:"curve"},action:{operation:"move",points:[
      {index:0,point:{x:expect.closeTo(1),y:.23,z:expect.closeTo(0)}},
      {index:1,point:{x:expect.closeTo(0),y:.23,z:expect.closeTo(1)}},
    ]}}]});
    f.tool.finish();await settle();expect(f.ports.execute).not.toHaveBeenCalled();
    f.ports.paint.mock.lastCall?.[0]?.rendered?.();await settle();
    expect(f.ports.execute.mock.calls).toEqual([[view,command]]);
  });
  it("does not write a grip move that native preview rejected",async()=>{
    const f=fixture();f.ports.peek.mockResolvedValue(undefined);
    f.tool.start("PointsOn","","m");await settle();
    const b=f.tool.binding()!;
    b.select([b.grips[1].key],"replace");
    f.tool.text("Delta=1,2,3");await settle();
    f.tool.finish();await settle();
    expect(f.ports.peek).toHaveBeenCalled();
    expect(f.ports.execute).not.toHaveBeenCalled();
    expect(f.ports.report).toHaveBeenLastCalledWith("info","The control edit cannot be previewed. Adjust the point and retry.");
  });
});
describe("passive PointsOn",()=>{
  it.each([["Top","top"],["Front","front"]] as const)(
    "%s follows the ordinary camera setter without dismissing four passive grips",async(name,preset)=>{
      const {tool,ports}=fixture();
      tool.start("PointsOn","","m");await settle();
      const grips=tool.binding()!.grips;
      const log=vi.fn(),setCameraPreset=vi.fn(),setViewportLayout=vi.fn(),noop=()=>false;
      const viewPorts={log,setCameraPreset,setViewportLayout} as unknown as ViewToolsPorts;
      const dispatch={
        exactV2:{active:()=>({}),locked:()=>true}, exactEligible:()=>true,
        documentStore:{getKernelReadProjectionV2:()=>view}, exactPicks:{get:()=>({})},
        exactCurveEdit:{control:tool,cancel:tool.cancel}, exactSurface:{cancel:noop}, solidTool:{cancel:noop},
        primitiveGate:{reset:noop},featurePicker:{cancel:noop},exactMove:{accepts:noop},
        rhinoOptionsRef:{current:{units:"m"}},projectNameRef:{current:"F10"},
        executeParsedBody:async(parsed:NonNullable<ReturnType<typeof resolveCommandInput>>)=>{
          routeViewTools(viewPorts,{parsed,spec:parsed.spec,name:parsed.spec.name});
        }, log,
      } as unknown as RunParsedCommandV2Ports;
      await runParsedCommandV2(dispatch,resolveCommandInput(name)!);
      expect(setViewportLayout).toHaveBeenCalledWith("single");
      expect(setCameraPreset).toHaveBeenCalledWith(preset);
      expect(grips).toHaveLength(4);expect(tool.binding()?.grips).toEqual(grips);
      expect(ports.execute).not.toHaveBeenCalled();
    });

  it("distinguishes a displayed lattice from a pressed grip, pending preview and explicit PointsOff",async()=>{
    const {tool,ports}=fixture(undefined,undefined,false);
    expect(tool.passivePointsOn()).toBe(false);
    tool.start("PointsOn","","m");expect(tool.passivePointsOn()).toBe(false);
    await settle();expect(tool.passivePointsOn()).toBe(true);
    const b=tool.binding()!,drag=b.begin(b.grips[1].key)!;
    expect(tool.passivePointsOn()).toBe(false);
    drag.hover([0.2,0,0]);await settle();expect(tool.passivePointsOn()).toBe(false);
    tool.start("PointsOff","","m");expect(tool.passivePointsOn()).toBe(false);
    expect(tool.binding()).toBeUndefined();expect(ports.execute).not.toHaveBeenCalled();
  });
});

describe("F10 SetPt native preview certification",()=>{
  it("keeps one authored pole and 256 whole points in one preview and one edit",async()=>{
    const points=Array.from({length:256},(_,i)=>({kind:"point" as const,entityId:"datum-"+i,documentId:view.documentId,revision:view.revision}));
    const peekSetPt=vi.fn<M2SetPtPeekV2>(async lease=>({kind:"projection",ghost:{lease,bodies:[],curves:[],
      points:points.map(({entityId},i)=>({entityId,point:{x:i,y:0,z:3}}))}}));
    const f=fixture(undefined,undefined,false,undefined,view,peekSetPt);
    f.tool.start("PointsOn","","m",undefined,undefined,()=>points);await settle();
    const b=f.tool.binding()!;b.select([b.grips[1].key],"replace");
    f.tool.text("SetPt 0,0,3");await settle();f.tool.finish();await settle();
    expect(f.ports.execute).not.toHaveBeenCalled();
    const painted=f.ports.paint.mock.lastCall![0]!;
    expect(painted.points).toHaveLength(256);
    painted.rendered!();await settle();
    expect(f.ports.execute).toHaveBeenCalledOnce();
    expect(f.ports.execute.mock.lastCall![1]).toMatchObject({type:"control_edit",edits:expect.any(Array)});
    expect((f.ports.execute.mock.lastCall![1] as {edits:unknown[]}).edits).toHaveLength(257);
  });
  it("does not accept new coordinates or axes while confirming the frozen preview",async()=>{
    const memory=createSetPtMemoryV2();
    let release!:()=>void;
    const peekSetPt:M2SetPtPeekV2=async lease=>{
      await new Promise<void>(resolve=>{release=resolve;});
      return {kind:"projection",ghost:{lease,bodies:[],curves:[],points:[
        {entityId:"datum",point:{x:0,y:0,z:3}},
      ]}};
    };
    const point={kind:"point" as const,entityId:"datum",documentId:view.documentId,revision:view.revision};
    const f=fixture(undefined,undefined,false,memory,view,peekSetPt);
    f.ownCommit();
    f.tool.start("PointsOn","","m",undefined,undefined,()=>[point]);await settle();
    const b=f.tool.binding()!;b.select([b.grips[1].key],"replace");
    f.tool.text("SetPt 0,0,3");await settle();f.tool.finish();await settle();
    const frozen=f.ports.session()!;
    frozen.exactCurveConstruction!.text("0,0,4");
    expect(frozen.exactDocumentText!("SetX=Yes")).toBe(true);
    expect(f.ports.session()).toBe(frozen);
    expect(frozen.options).toMatchObject({SetX:"No",Z:"3 m"});
    expect(f.ports.report).toHaveBeenLastCalledWith("info",expect.stringContaining("frozen"));
    release();await settle();
    f.ports.paint.mock.lastCall![0]!.rendered!();await settle();
    expect(f.ports.execute).toHaveBeenCalledOnce();
    expect(f.ports.execute.mock.lastCall![1]).toMatchObject({edits:[{
      action:{axes:[false,false,true],world_point:{x:0,y:0,z:3}},
    },expect.anything()]});
    expect(memory.read().axes).toEqual([false,false,true]);
  });
  it.each(["unchanged","rejected"] as const)("does not write a %s control preview",async kind=>{
    const f=fixture(undefined,undefined,true,undefined,view,async()=>kind==="unchanged"?{kind:"unchanged"}:{kind:"rejected"});
    f.tool.start("PointsOn","","m");await settle();
    const b=f.tool.binding()!;b.select([b.grips[1].key],"replace");
    f.tool.text("SetPt 0,0,3");await settle();f.tool.finish();await settle();
    expect(f.ports.execute).not.toHaveBeenCalled();
    expect(f.tool.binding()?.selected).toEqual([b.grips[1].key]);
    expect(f.ports.session()?.commandName).toBe(kind==="unchanged"?"PointsOn":"SetPt");
  });
});
