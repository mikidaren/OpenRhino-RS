import {describe,expect,it,vi} from "vitest";
import {applyInteractivePoint,applyInteractiveTextInput,computeInteractivePreview,startInteractiveSession} from "../rhino/interactive";
import {DocumentStore} from "./documentStore";
import {createExactAppSessionV2} from "./exactAppSessionV2";
import {createExactMoveAppToolV2} from "./exactMoveAppToolV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {InteractiveSessionState} from "../types/blueprint";
import type {MeasurementUnit} from "../core/measurement";
import type {PreviewFrameV2,SplitPreviewPortV2} from "./splitResultPreviewV2";
import type {M2Command,M2Ghost} from "./m2ToolPortsV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {stagedCopySnaps} from "../viewport/stagedCopySnaps";
import {m2PreviewIds,m2PreviewPlan,m2PreviewRows} from "./m2PreviewV2";

async function fixture(plane=WORLD_TOP_CPLANE,mixed=false,preview?:Pick<SplitPreviewPortV2,"peek"|"paint">){
  const calls:{op:string;expectedRevision?:number;command?:unknown}[]=[],store=new DocumentStore<null>("mm");
  const xyz={x:0,y:0,z:0}, placement={origin:xyz,x_axis:{...xyz,x:1},y_axis:{...xyz,y:1},normal:{...xyz,z:1}};
  let revision=0;
  const exact=createExactAppSessionV2(store,false,()=>({async send(json){
    const q=JSON.parse(json),base=revision;calls.push(q);
    if(q.op==="execute")revision++;
    const views=q.op==="read"&&revision>0?[{entityId:"body",display:{kind:"body",status:"ready",placement,
      positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
      edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face"],edgeSegmentIds:["edge"]}},
      {entityId:"line",display:{kind:"curve",status:"ready",representation:"line",placement:{...placement,origin:{x:2,y:3,z:2}},positions:[[0,0,0],[2,0,0]]}}]:[];
    const result=q.op==="read"?{op:q.op,views,undoDepth:revision,redoDepth:0}:q.op==="execute"?
      {op:q.op,reply:{base_revision:base,revision,output:{kind:"edited"}}}:{op:q.op};
    return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId:q.documentId,revision,result})};
  },dispose(){}}),()=>"doc");
  const owner=(await exact.ensure(()=>true))!;
  await owner.controller.execute(exact.current()!,{type:"box"});
  calls.length=0;
  const binding=bindKernelViewportV2(store.getKernelReadProjectionV2()!,exact.current);
  let session:InteractiveSessionState|null=null,units:MeasurementUnit="mm",cplane=structuredClone(plane);
  const body={intent:"body" as const,pick:binding.resolve(binding.view.caches[0],"face",0)!};

  const curve={kind:"curve" as const,entityId:"line",...exact.current()!};
  expect(binding.mintCurveAuthority(curve,()=>true)).toBe(true);
  const mixedSelection={view:binding.view,group:{bodies:[body.pick],curves:[curve]}};
  const bodySelection={view:binding.view,body};
  let selection:NonNullable<ReturnType<import("./exactMoveAppToolV2").ExactMoveToolPortsV2["read"]>>["selection"]=
    mixed?mixedSelection:bodySelection;
  const frame=()=>({...exact.current()!,owner,cplane,viewportGeneration:1});
  const copies=vi.fn(async()=>({kind:"published" as const,revision:2}));
  const report=vi.fn();
  const tool=createExactMoveAppToolV2(()=>({
    readFrame:frame,read:()=>({binding,selection,units,frame:frame()}),
    readSession:()=>session,setSession:n=>{session=n;},observe:store.subscribe,
    execute:(lease,command)=>owner.controller.execute(lease,command),
    executeCopies:copies,report,alignPreview:preview,
  }));
  const source=()=>({session:session!,frame:session!.viewportPointFrame!,generation:1});
  return {sourceId:binding.view.documentId,tool,source,calls,copies,store,report,select(){selection=bodySelection;},
    selectCurve(){selection={view:binding.view,curve};},deselect(){selection={};},get session(){return session;},changeUnits(){units="m";},
    changePlane(){cplane={...cplane,origin:[0,0,1]};},reselect(){selection={...bodySelection};}};
}

describe("exact Move point tool",()=>{
  it("requires the current viewport receipt at both points and executes exactly one Rust transport mutation",async()=>{
    const f=await fixture();
    f.tool.start();
    expect(f.session?.selectedTargetIds).toEqual(["body"]);
    const old=f.source();
    await f.tool.point([0,0,0],undefined);
    await f.tool.point([0,0,0],{...old,generation:3});
    expect(f.session?.stepIndex).toBe(0);
    await f.tool.point([1,2,3],old);
    expect(f.session?.stepIndex).toBe(1);
    await f.tool.point([3,2,1],old);
    expect(f.calls).toEqual([]);
    const ghost=computeInteractivePreview(f.session!,[3,2,1],[]);
    expect(ghost.meshes[0]?.positions).toEqual([[2,0,-2],[3,0,-2],[2,1,-2]]);
    expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
    const target=f.source();
    await Promise.all([f.tool.point([3,2,1],target),f.tool.point([3,2,1],target)]);
    expect(f.calls.map(q=>q.op)).toEqual(["execute","read"]);
    expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{type:"transform_batch",targets:[{kind:"entity",id:"body"}],transform:{kind:"move",world_displacement:{x:2,y:0,z:-2}}}});
    expect(f.session).toBeNull();
    expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
    expect(f.report).toHaveBeenLastCalledWith("result","Exact Move complete.");
  });
  it("retiring units, CPlane, selection, or Escape after the first point sends no mutation",async()=>{
    for(const change of ["changeUnits","changePlane","reselect","cancel"] as const){
      const f=await fixture();
      f.tool.start();
      await f.tool.point([1,2,3],f.source());
      const old=f.source();
      if(change==="cancel")f.tool.cancel();else f[change]();
      f.tool.reconcile();
      expect(f.session).toBeNull();
      await f.tool.point([4,4,4],old);
      expect(f.calls).toEqual([]);
    }
  });
});


describe("leased Rhino transforms",()=>{
  it.each(["point","length","factor"])("Scale1D keeps its base/reference axis and stretches only along it by %s",async mode=>{
    const f=await fixture();
    f.tool.start("Scale1D");
    await f.tool.point([0,0,0],f.source());
    if(mode==="factor"){
      expect(f.tool.text("2",[1,0,0])).toBe(true);
      expect(f.calls).toEqual([]);
    }
    await f.tool.point([1,0,0],f.source());
    if(mode!=="factor"){
      const ghost=computeInteractivePreview(f.session!,[2,2,0],[]);
      expect(ghost.meshes[0]?.positions).toEqual([[0,0,0],[2,0,0],[0,1,0]]);
      expect(f.calls).toEqual([]);
      if(mode==="point")await f.tool.point([2,2,0],f.source());
      else f.tool.text("2000",[1,0,0]);
    }
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls.map(q=>q.op)).toEqual(["execute","read"]);
    expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{type:"transform_batch",targets:[{kind:"entity",id:"body"}],
      transform:mode==="factor"?{kind:"scale",factors:{x:2,y:1,z:1}}:{kind:"scale_reference",axes:[true,false,false],reference_length:1,target_length:2}}});
    expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
  });

  it("uses the captured construction plane normal for both Rotate ghost and native request",async()=>{
    const f=await fixture(WORLD_FRONT_CPLANE);
    f.tool.start("Rotate");
    await f.tool.point([0,0,0],f.source());
    await f.tool.point([1,0,0],f.source());
    const ghost=computeInteractivePreview(f.session!,[0,0,1],[]);
    const point=ghost.meshes[0]?.positions[1];
    expect(point?.[0]).toBeCloseTo(0,12);
    expect(point?.[1]).toBeCloseTo(0,12);
    expect(point?.[2]).toBeCloseTo(1,12);
    expect(f.calls).toEqual([]);
    await f.tool.point([0,0,1],f.source());
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{type:"transform_batch",targets:[{kind:"entity",id:"body"}],
      transform:{kind:"rotate",world_axis:{x:0,y:-1,z:0},quarter_turns:1}}});
  });

  it("routes a noncardinal native mirror to mirror_plane",async()=>{
    const f=await fixture();
    f.tool.start("Mirror");
    await f.tool.point([0,0,0],f.source());
    expect(computeInteractivePreview(f.session!,[1,1,0],[]).meshes).toHaveLength(1);
    await f.tool.point([1,1,0],f.source());
    expect(f.calls[0]).toMatchObject({command:{type:"transform_batch",
      transform:{kind:"mirror_plane",world_origin:{x:0,y:0,z:0}}}});
    expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
  });

  it.each([
    ["Mirror","mirror_plane","world_normal",{x:expect.closeTo(-4e-8,12),y:expect.closeTo(1,12),z:0}],
    ["Scale1D","scale_axis","world_axis",{x:expect.closeTo(1,12),y:expect.closeTo(4e-8,12),z:0}],
    ["Rotate3D","rotate_angle","world_axis",{x:expect.closeTo(1,12),y:expect.closeTo(4e-8,12),z:0}],
  ] as const)("%s preserves the picked direction just off a base axis",async(name,kind,key,direction)=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    f.tool.start(name);
    await f.tool.point([0,0,0],f.source());
    await f.tool.point([1,4e-8,0],f.source());
    if(name==="Scale1D")await f.tool.point([2,8e-8,0],f.source());
    if(name==="Rotate3D"){
      await f.tool.point([0,1,0],f.source());
      await f.tool.point([0,0,1],f.source());
    }
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls.map(q=>q.op)).toEqual(["execute","read"]);
    expect(f.calls[0]).toMatchObject({command:{type:"transform_batch",transform:{kind,[key]:direction}}});
  });

  it("supports Rotate on curve-only and mixed selections across any pane without single Perspective lock",async()=>{
    const f=await fixture(WORLD_FRONT_CPLANE,true);
    f.tool.start("Rotate");
    expect(f.session?.viewportPointFrame?.anyPane).toBe(true);
    expect(f.session?.selectedTargetIds).toEqual(["body","line"]);
    await f.tool.point([0,0,0],f.source());
    f.tool.text("45",[1,0,0]);
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls[0]).toMatchObject({command:{type:"transform_batch",
      targets:[{kind:"entity",id:"body"},{kind:"entity",id:"line"}],
      transform:{kind:"rotate_angle",world_axis:{x:0,y:-1,z:0},radians:Math.PI/4}}});

    const curveOnly=await fixture();
    curveOnly.selectCurve();
    curveOnly.tool.start("Rotate");
    expect(curveOnly.session?.selectedTargetIds).toEqual(["line"]);
    await curveOnly.tool.point([0,0,0],curveOnly.source());
    curveOnly.tool.text("30",[1,0,0]);
    await vi.waitFor(()=>expect(curveOnly.session).toBeNull());
    expect(curveOnly.calls[0]).toMatchObject({command:{type:"transform_batch",
      targets:[{kind:"entity",id:"line"}],
      transform:{kind:"rotate_angle",world_axis:{x:0,y:0,z:1},radians:Math.PI/6}}});
  });

  it("supports interactive Rotate3D with 4 picks, 2-point axis + typed angle, and Copy=Yes",async()=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    f.tool.start("Rotate3D");
    await f.tool.point([0,0,0],f.source());
    await f.tool.point([1,1,0],f.source());
    f.tool.text("45",[0,0,1]);
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls[0]).toMatchObject({command:{type:"transform_batch",
      targets:[{kind:"entity",id:"body"},{kind:"entity",id:"line"}],
      transform:{kind:"rotate_angle",world_pivot:{x:0,y:0,z:0}}}});
    const axis=(f.calls[0]!.command as {transform:{world_axis:{x:number;y:number;z:number}}}).transform.world_axis;
    expect(axis.x).toBeCloseTo(Math.SQRT1_2,12);
    expect(axis.y).toBeCloseTo(Math.SQRT1_2,12);
    expect(axis.z).toBeCloseTo(0,12);

    const copy=await fixture();
    copy.tool.start("Rotate3D",{Copy:"Yes"});
    await copy.tool.point([0,0,0],copy.source());
    await copy.tool.point([0,0,1],copy.source());
    await copy.tool.point([1,0,0],copy.source());
    expect(computeInteractivePreview(copy.session!,[0,1,0],[]).meshes).toHaveLength(1);
    await copy.tool.point([0,1,0],copy.source());
    await vi.waitFor(()=>expect(copy.session).toBeNull());
    expect(copy.calls[0]).toMatchObject({command:{type:"copy_batch",
      transform:{kind:"rotate",world_axis:{x:0,y:0,z:1},quarter_turns:1}}});
  });

  it("supports Rotate3D explicit parameters and bare Rotate <degrees> shorthand around selection center",async()=>{
    const r3=await fixture(WORLD_TOP_CPLANE,true);
    await r3.tool.explicit("Rotate3D","Angle=35 Center=0,0,0 Axis=1,2,3");
    expect(r3.calls[0]).toMatchObject({command:{type:"transform_batch",
      targets:[{kind:"entity",id:"body"},{kind:"entity",id:"line"}],
      transform:{kind:"rotate_angle",radians:(35*Math.PI)/180}}});

    const bare=await fixture();
    await bare.tool.explicit("Rotate","45");
    expect(bare.calls[0]).toMatchObject({command:{type:"transform_batch",
      targets:[{kind:"entity",id:"body"}],
      transform:{kind:"rotate_angle",world_pivot:{x:0.5,y:0.5,z:0},world_axis:{x:0,y:0,z:1},radians:Math.PI/4}}});
  });

  it("uses clear multi-modal post-select prompt without single Perspective wording",async()=>{
    const f=await fixture();
    f.deselect();
    f.tool.start("Rotate");
    expect(f.session?.prompt).toContain("bodies, surfaces, curves, or points");
    expect(f.session?.prompt).not.toContain("single Perspective");
  });
});


it("postselection waits for Enter, then typed world and relative Move points submit one exact displacement",async()=>{
  const f=await fixture();
  f.deselect();
  f.tool.start();
  expect(f.session?.options.__selecting).toBe("Yes");
  f.select();
  expect(f.session?.options.__selecting).toBe("Yes");
  expect(f.tool.text("",[0,0,0])).toBe(true);
  expect(f.session?.prompt).toBe("Point to move from:");
  f.tool.text("w3,2,1",[0,0,0]);
  await vi.waitFor(()=>expect(f.session?.pickedPoints).toEqual([[3,2,1]]));
  f.tool.text("r0,3,0",[0,0,0]);
  await vi.waitFor(()=>expect(f.session).toBeNull());
  expect(f.calls).toHaveLength(2);
  expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{type:"transform_batch",transform:{kind:"move",world_displacement:{x:0,y:3,z:0}}}});
});

it("shows each staged exact Copy, sends one atomic batch on Enter, and none on Escape",async()=>{
  const f=await fixture();
  const picks=async()=>{
    f.tool.start("Copy");
    await f.tool.point([1,2,0],f.source());
    await f.tool.point([3,2,0],f.source());
    await f.tool.point([1,5,0],f.source());
    const preview=computeInteractivePreview(f.session!,[1,7,0],[]);
    expect(preview.meshes).toEqual([]);
    expect(preview.exactCopyGhost).toEqual({source:f.session!.exactGhostMesh,cursor:[1,7,0],picked:[[1,2,0],[3,2,0],[1,5,0]]});
    expect(preview.exactCopyGhost?.source).toBe(f.session?.exactGhostMesh);
    const rows=stagedCopySnaps(f.session!);
    expect(rows?.points).toContainEqual({kind:"Mid",point:[2.5,0,0]});
    expect(rows?.points).toContainEqual({kind:"End",point:[1,3,0]});
    expect(rows?.points).not.toContainEqual({kind:"End",point:[1,5,0]}); // cursor ghost
    expect(rows?.segments).toEqual([{a:[2,0,0],b:[3,0,0],closedCurve:false},{a:[0,3,0],b:[1,3,0],closedCurve:false}]);
    expect(f.copies).not.toHaveBeenCalled();
  };
  await picks();f.tool.cancel();
  expect(f.session).toBeNull();expect(f.copies).not.toHaveBeenCalled();
  await picks();f.tool.text("",[1,7,0]);f.tool.text("",[1,7,0]);
  await vi.waitFor(()=>expect(f.session).toBeNull());
  expect(f.copies).toHaveBeenCalledTimes(1);
  expect(f.copies).toHaveBeenCalledWith({documentId:f.sourceId,revision:1},"body",[[2,0,0],[0,3,0]]);
  expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
});


// Real native command state: legal destination count, not display mesh count,
// determines accepted independent Copy stations.
it("stages and confirms more than the old 128 station preview ceiling in one native edit",async()=>{
  const f=await fixture(WORLD_TOP_CPLANE,true);
  f.tool.start("Copy");await f.tool.point([0,0,0],f.source());
  for(let i=1;i<=140;i++)await f.tool.point([i*3,0,0],f.source());
  expect(f.session?.pickedPoints).toHaveLength(141);
  const preview=computeInteractivePreview(f.session!,[0,8,0],[]);
  expect(preview.exactCopyGhost?.picked).toHaveLength(141);
  expect(preview.exactCopyGhost?.source).toBe(f.session?.exactGhostMesh);
  expect(f.calls).toHaveLength(0);
  f.tool.text("",[0,8,0]);await vi.waitFor(()=>expect(f.session).toBeNull());
  expect(f.calls.filter(q=>q.op==="execute")).toHaveLength(1);
  const command=f.calls[0].command as {type:string;outputs:unknown[];pattern:{world_displacements:unknown[]}};
  expect(command.type).toBe("array_batch");expect(command.outputs).toHaveLength(280);
  expect(command.pattern.world_displacements).toHaveLength(140);
});

describe("mixed exact batch transforms",()=>{
  it("moves an exact body and curve together with one native command and a visible line ghost",async()=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    f.tool.start("Move");
    expect(f.session?.prompt).toBe("Point to move from:");
    await f.tool.point([1,2,0],f.source());
    const ghost=computeInteractivePreview(f.session!,[3,2,0],[]);
    expect(ghost.meshes[0]?.edges).toEqual([[2,0,0],[3,0,0],[4,3,2],[6,3,2]]);
    expect(f.calls).toHaveLength(0);
    await f.tool.point([3,2,0],f.source());
    expect(f.calls.map(q=>q.op)).toEqual(["execute","read"]);
    expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{
      type:"transform_batch",targets:[{kind:"entity",id:"body"},{kind:"entity",id:"line"}],
      transform:{kind:"move",world_displacement:{x:2,y:0,z:0}},
    }});
  });

  it("places one mixed group copy atomically through the native CopyBatch contract",async()=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    f.tool.start("Copy");
    await f.tool.point([1,2,0],f.source());
    await f.tool.point([3,2,0],f.source());
    expect(f.calls).toHaveLength(0);
    f.tool.text("",[3,2,0]);
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls.map(q=>q.op)).toEqual(["execute","read"]);
    expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{
      type:"copy_batch",copies:[
        {source:{kind:"entity",id:"body"},destination:{kind:"entity",entity_id:expect.any(String),object_id:null}},
        {source:{kind:"entity",id:"line"},destination:{kind:"entity",entity_id:expect.any(String),object_id:null}},
      ],transform:{kind:"move",world_displacement:{x:2,y:0,z:0}},
    }});
  });

  it("Scale2D uses the captured Front construction plane for the reference, ghost, and batch transform",async()=>{
    const f=await fixture(WORLD_FRONT_CPLANE,true);
    f.tool.start("Scale2D");
    await f.tool.point([0,0,0],f.source());
    await f.tool.point([0,0,1],f.source());
    expect(f.session?.pickedPoints).toHaveLength(2);
    const ghost=computeInteractivePreview(f.session!,[0,0,2],[]);
    expect(ghost.meshes[0]?.edges.slice(-2)).toEqual([[4,3,4],[8,3,4]]);
    await f.tool.point([0,0,2],f.source());
    expect(f.calls).toHaveLength(2);
    expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{
      type:"transform_batch",transform:{kind:"scale_reference",axes:[true,false,true],reference_length:1,target_length:2},
    }});
  });
});

it("uses native mixed translation/copy for explicit world vectors with document units",async()=>{
  const move=await fixture(WORLD_TOP_CPLANE,true);
  await move.tool.explicit("Move","Delta=1000,2m,-500");
  expect(move.calls[0]).toMatchObject({command:{type:"transform_batch",targets:[{kind:"entity",id:"body"},{kind:"entity",id:"line"}],
    transform:{kind:"move",world_displacement:{x:1,y:2,z:-0.5}}}});
  const copy=await fixture(WORLD_TOP_CPLANE,true);
  await copy.tool.explicit("Copy","Delta=1000,2m,-500");
  expect(copy.calls[0]).toMatchObject({command:{type:"copy_batch",transform:{kind:"move",world_displacement:{x:1,y:2,z:-0.5}}}});
});

it("routes arbitrary-angle Rotate, diagonal Mirror, and diagonal Scale1D to general native transforms",async()=>{
  const r=await fixture(WORLD_TOP_CPLANE,true);
  await r.tool.explicit("Rotate","Angle=45 Center=0,0,0 Axis=0,0,1");
  expect(r.calls[0]).toMatchObject({command:{type:"transform_batch",
    transform:{kind:"rotate_angle",world_pivot:{x:0,y:0,z:0},world_axis:{x:0,y:0,z:1},radians:Math.PI/4}}});
  const m=await fixture(WORLD_TOP_CPLANE,true);
  await m.tool.explicit("Mirror","Point=0,0,0 Normal=1,1,0");
  expect(m.calls[0]).toMatchObject({command:{type:"transform_batch",
    transform:{kind:"mirror_plane",world_origin:{x:0,y:0,z:0}}}});
  const s=await fixture(WORLD_TOP_CPLANE,true);
  await s.tool.explicit("Scale1D","Factor=2 Center=0,0,0 Axis=1,1,0");
  expect(s.calls[0]).toMatchObject({command:{type:"transform_batch",
    transform:{kind:"scale_axis",world_pivot:{x:0,y:0,z:0},factor:2}}});
});

it("reports invalid explicit input without sending any native mutation",async()=>{
  const f=await fixture(WORLD_TOP_CPLANE,true);
  await f.tool.explicit("Move","Delta=10,20,30 Unknown=yes");
  expect(f.calls).toEqual([]);
  expect(f.report).toHaveBeenLastCalledWith("info",expect.stringContaining("invalid"));
});

it("renders a curve-only ghost without creating surface triangles",async()=>{
  const f=await fixture();
  f.selectCurve();
  f.tool.start("Move");
  f.tool.text("",[0,0,0]);
  expect(f.session?.pickedPoints).toEqual([[3,3,2]]);
  const ghost=computeInteractivePreview(f.session!,[4,3,2],[]);
  expect(ghost.meshes[0]).toMatchObject({positions:[],indices:[],edges:[[3,3,2],[5,3,2]]});
  await f.tool.point([4,3,2],f.source());
  expect(f.calls[0]).toMatchObject({command:{type:"transform_batch",targets:[{kind:"entity",id:"line"}],
    transform:{kind:"move",world_displacement:{x:1,y:0,z:0}}}});
});

it("stages every mixed Copy destination and sends one native nonuniform station batch",async()=>{
  const f=await fixture(WORLD_TOP_CPLANE,true);
  f.tool.start("Copy");
  await f.tool.point([1,1,0],f.source());
  await f.tool.point([2,1,0],f.source());
  await f.tool.point([3,2,0],f.source());
  expect(f.session?.pickedPoints).toEqual([[1,1,0],[2,1,0],[3,2,0]]);
  expect(f.calls).toEqual([]);
  expect(f.report).toHaveBeenLastCalledWith("info",expect.stringContaining("2 positions staged"));
  f.tool.text("",[3,2,0]);
  await vi.waitFor(()=>expect(f.session).toBeNull());
  expect(f.calls[0]).toMatchObject({command:{type:"array_batch",targets:[{kind:"entity",id:"body"},{kind:"entity",id:"line"}],
    pattern:{kind:"translations",world_displacements:[{x:1,y:0,z:0},{x:2,y:1,z:0}]},
    outputs:Array.from({length:4},()=>({kind:"entity",entity_id:expect.any(String),object_id:null}))}});
  expect(f.calls.filter(q=>q.op==="execute")).toHaveLength(1);
});

describe("whole-millimetre Move",()=>{
  it.each([
    ["r600mm,-150mm,3001mm",[600,-150,3001]],
    ["w750mm,-150mm,3001mm",[600,-150,3001]],
    ["600mm",[600,0,0]],
  ])("sends one integer displacement for %s without converting through a metre difference",async(raw,delta)=>{
    const f=await fixture();
    f.tool.start("Move");
    await f.tool.point([0.15,0,0],f.source());
    expect(computeInteractivePreview(f.session!,[0.75,0,0],[]).meshes).toHaveLength(1);
    f.tool.text(String(raw),[0.75,0,0]);
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls.map(q=>q.op)).toEqual(["execute","read"]);
    expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{type:"move_mm",body:"body",world_displacement_mm:delta}});
  });
  it("allows a typed current base and keeps invalid scalar/vector inputs read-only",async()=>{
    const f=await fixture();
    f.tool.start("Move");
    f.tool.text("w150mm,0,0",[0,0,0]);
    expect(f.session?.pickedPoints).toEqual([[0.15,0,0]]);
    for(const raw of ["600mm","0.001mm","r600mm,2mx,0","r67108865mm,0,0","r0mm,0,0"]){
      f.tool.text(raw,[1,1,0]);expect(f.calls).toEqual([]);
      expect(f.session?.pickedPoints).toEqual([[0.15,0,0]]);
    }
    f.tool.text("r600mm,0,0",[1,1,0]);
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls[0]?.command).toEqual({type:"move_mm",body:"body",world_displacement_mm:[600,0,0]});
  });
  it.each([false,true])("moves a whole mixed/curve selection by decimal millimetres atomically (curve-only=%s)",async(curveOnly)=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    if(curveOnly)f.selectCurve();
    f.tool.start("Move");await f.tool.point([0,0,0],f.source());
    f.tool.text("r600mm,0,0",[1,0,0]);
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls[0]).toMatchObject({command:{type:"transform_batch",targets:curveOnly?[{kind:"entity",id:"line"}]:[{kind:"entity",id:"body"},{kind:"entity",id:"line"}],
      transform:{kind:"move",world_displacement:{x:.6,y:0,z:0}}}});
    expect(f.calls.filter(q=>q.op==="execute")).toHaveLength(1);
  });
  it("accepts a physical oblique cursor direction for a 600mm mixed move",async()=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    f.tool.start("Move");await f.tool.point([0,0,0],f.source());
    f.tool.text("600mm",[1,1,0]);
    await vi.waitFor(()=>expect(f.session).toBeNull());
    const packet=f.calls[0]!.command as {type:string;transform:{world_displacement:{x:number;y:number;z:number}}};
    expect(packet.type).toBe("transform_batch");
    const d=packet.transform.world_displacement;
    expect(Math.hypot(d.x,d.y,d.z)).toBeCloseTo(.6,12);
    expect(d.x).toBeCloseTo(d.y,12);
    expect(f.calls.filter(q=>q.op==="execute")).toHaveLength(1);
  });
  it("keeps mixed selections atomic when their integer mm vector is exactly representable in binary metres",async()=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    f.tool.start("Move");await f.tool.point([0,0,0],f.source());
    f.tool.text("r1000mm,-125mm,0",[1,0,0]);
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls.map(q=>q.op)).toEqual(["execute","read"]);
    expect(f.calls[0]?.command).toEqual({type:"transform_batch",targets:[{kind:"entity",id:"body"},{kind:"entity",id:"line"}],
      transform:{kind:"move",world_displacement:{x:1,y:-0.125,z:0}}});
  });
  it("uses the same exact integer contract for an explicit world delta",async()=>{
    const f=await fixture();
    await f.tool.explicit("Move","Delta=600mm,-150mm,3001mm");
    expect(f.calls[0]?.command).toEqual({type:"move_mm",body:"body",world_displacement_mm:[600,-150,3001]});
  });
});

describe("exact mixed-unit compatibility",()=>{
  it.each([
    ["Delta=600,0,0",{x:.6,y:0,z:0},[600,0,0]],
    ["Delta=0.6m,0,0",{x:.6,y:0,z:0},[600,0,0]],
    ["Delta=-150,0,3001",{x:-.15,y:0,z:3.001},[-150,0,3001]],
    ["Delta=62.5,0,0",{x:.0625,y:0,z:0}],
    ["Delta=125mm,0,0",{x:.125,y:0,z:0}],
    ["Delta=125mm,1m,0",{x:.125,y:1,z:0}],
    ["Delta=62.5mm,25cm,0",{x:.0625,y:.25,z:0}],
    ["Delta=125.0mm,500,0",{x:.125,y:.5,z:0}],
    ["Delta=0mm,125in,0",{x:0,y:3.175,z:0},[0,3175,0]],
  ])("preserves exactly representable native routes for %s",async(raw,delta,mm?:number[])=>{
    const f=await fixture();
    await f.tool.explicit("Move",String(raw));
    expect(f.calls[0]?.command).toMatchObject(mm?{type:"move_mm",world_displacement_mm:mm}:
      {type:"transform_batch",transform:{kind:"move",world_displacement:delta}});
  });
  it.each([false,true])("keeps certified directional length for mixed=%s",async(mixed)=>{
    const f=await fixture(WORLD_TOP_CPLANE,mixed);
    f.tool.start("Move");await f.tool.point([0,0,0],f.source());
    f.tool.text("5000mm",[3,4,0]);
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls.map(q=>q.op)).toEqual(["execute","read"]);
    expect(f.calls[0]?.command).toMatchObject({type:"transform_batch",transform:{kind:"move",world_displacement:{x:3,y:4,z:0}}});
  });
  it("does not round near-but-uncertified input into a dyadic or integer displacement",async()=>{
    const f=await fixture();
    for(const raw of ["Delta=600.00000000000001mm,0,0","Delta=62.5000000000000001mm,0,0","Delta=0.1mm,1m,0","Delta=600.00000000000001,0,0","Delta=0.60000000000000001m,0,0"]){
      await f.tool.explicit("Move",raw);expect(f.calls).toEqual([]);
    }
  });
});

describe("explicit native ScaleNU / existing Scale3D alias",()=>{
  it.each(["ScaleNU","Scale3D"])("uses one native mixed world XYZ batch for %s",async name=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    expect(f.tool.accepts(name)).toBe(true);
    await f.tool.explicit(name,"Factors=2,3,4 Center=1000,2000,3000");
    expect(f.calls[0]).toMatchObject({command:{type:"transform_batch",targets:[{kind:"entity",id:"body"},{kind:"entity",id:"line"}],transform:{kind:"scale",world_pivot:{x:1,y:2,z:3},factors:{x:2,y:3,z:4}}}});
    expect(f.calls.filter(q=>q.op==="execute")).toHaveLength(1);
  });
  it("permits a single CopyBatch with native destinations and refuses invalid factors or extra keys",async()=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    await f.tool.explicit("ScaleNU","Center=0,0,0 Factors=2,3,4 Copy=Yes");
    expect(f.calls[0]).toMatchObject({command:{type:"copy_batch",transform:{kind:"scale",world_pivot:{x:0,y:0,z:0},factors:{x:2,y:3,z:4}}}});
    const c=f.calls[0].command as Extract<import("./exactTransformGestureV2").ExactTransformCommandV2,{type:"copy_batch"}>;
    expect(c.copies.map(x=>x.source.id)).toEqual(["body","line"]);
    expect(new Set(c.copies.map(x=>x.destination.kind==="entity"?x.destination.entity_id:x.destination.instance_id)).size).toBe(2);
    for(const raw of ["Factors=2,0,4 Center=0,0,0","Factors=-1,2,3 Center=0,0,0","Factors=2,3 Center=0,0,0","Factors=2,3,4","Factors=2,3,4 Center=0,0,0 Copy=Maybe","Factors=2,3,4 Center=0,0,0 X=1"]){
      const invalid=await fixture(WORLD_TOP_CPLANE,true);
      await invalid.tool.explicit("Scale3D",raw);
      expect(invalid.calls).toEqual([]);
      expect(invalid.report).toHaveBeenCalled();
      expect(invalid.report.mock.calls.slice(-1)[0]?.[1]).not.toContain("enter the bare command");
    }
  });
  it("does not enter a fake three-axis picking session for the bare command",async()=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    f.tool.start("ScaleNU");expect(f.session).toBeNull();expect(f.calls).toEqual([]);
    expect(f.report).toHaveBeenLastCalledWith("info",expect.stringContaining("three-axis"));
    f.deselect();f.tool.start("Scale3D");expect(f.session).toBeNull();expect(f.calls).toEqual([]);
    await f.tool.explicit("ScaleNU","Factors=2,3,4 Center=0,0,0");expect(f.calls).toEqual([]);
  });
});

describe("Align ordinary transform controller",()=>{
  it("keeps clicks in selection until Enter, routes the reference to Rust once, and never commits its guide",async()=>{
    const f=await fixture(WORLD_FRONT_CPLANE,true);
    expect(f.tool.accepts("Align")).toBe(true);f.tool.start("Align");
    expect(f.session?.exactTransformPostSelect?.()).toBe(true);
    expect(f.session?.viewportPointFrame).toBeUndefined();expect(f.calls).toEqual([]);
    const old=f.session!;old.exactDocumentFinish!();
    expect(old.exactTransformPostSelect?.()).toBe(false);
    expect(Object.keys(f.session!.options)).toEqual(["Left","Right","Bottom","Top","HorizCenter","VertCenter"]);
    f.session!.exactDocumentText!("HorizCenter");
    const s=f.session!,source=f.source();
    const preview=computeInteractivePreview(s,[3,4,5],[]);
    expect(preview.guideLines).toEqual([{from:[0,0,5],to:[1,0,5],dashed:false,infiniteDirection:[1,0,0]}]);
    expect(preview.meshes).toEqual([]);expect(preview.curves).toEqual([]);
    s.exactDocumentPoint!([3,4,5],{...source,session:old});expect(f.calls).toEqual([]);
    s.exactDocumentPoint!([3,4,5],source);s.exactDocumentPoint!([3,4,5],source);
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls.map(x=>x.op)).toEqual(["execute","read"]);
    expect(f.calls[0]).toMatchObject({expectedRevision:1,command:{type:"transform_batch",targets:[{kind:"entity",id:"body"},{kind:"entity",id:"line"}],transform:{kind:"align",world_axis:"z",anchor:"center",world_coordinate:5}}});
    expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
  });
  it.each(["escape","units","foreign selection"])("does not publish through a retired %s lease",async(key)=>{
    const f=await fixture();f.tool.start("Align");f.session!.exactDocumentFinish!();f.session!.exactDocumentText!("Right");
    const old=f.source();if(key==="escape")f.session!.exactDocumentCancel!();if(key==="units")f.changeUnits();if(key==="foreign selection")f.selectCurve();
    f.tool.reconcile();old.session.exactDocumentPoint!([1,2,3],old);expect(f.session).toBeNull();expect(f.calls).toEqual([]);
  });
  it("accepts ordinary reference coordinates in document units on the active elevation",async()=>{
    const f=await fixture(WORLD_FRONT_CPLANE);f.tool.start("Align");f.session!.exactDocumentFinish!();f.tool.text("Top",[0,0,0]);
    f.tool.text("2000,5000",[0,0,0]);await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls[0]?.command).toMatchObject({transform:{kind:"align",world_axis:"z",anchor:"max",world_coordinate:5}});
  });
});

describe("multi-modal Scale1D and relaxed shorthands",()=>{
  it("runs interactive 3-point non-dyadic Scale1D on mixed selection (body + curve) with Copy=Yes",async()=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    f.tool.start("Scale1D",{Copy:"Yes"});
    await f.tool.point([0,0,0],f.source());
    await f.tool.point([32.5,0,0],f.source());
    await f.tool.point([58.1,0,0],f.source());
    await vi.waitFor(()=>expect(f.session).toBeNull());
    expect(f.calls[0]).toMatchObject({command:{type:"copy_batch",transform:{kind:"scale_reference",axes:[true,false,false],reference_length:32.5,target_length:58.1}}});
  });

  it("supports Curve-only and Front elevation CPlane Scale1D",async()=>{
    const c=await fixture(WORLD_FRONT_CPLANE);
    c.selectCurve();
    c.tool.start("Scale1D");
    await c.tool.point([0,0,0],c.source());
    await c.tool.point([0,0,10],c.source());
    await c.tool.point([0,0,17.9],c.source());
    await vi.waitFor(()=>expect(c.session).toBeNull());
    expect(c.calls[0]).toMatchObject({command:{type:"transform_batch",targets:[{kind:"entity",id:"line"}],transform:{kind:"scale_reference",axes:[false,false,true],reference_length:10,target_length:17.9}}});
  });

  it("supports Scale1D bare factor, named axis, oblique axis, 3-point CLI, Scale and Scale2D shorthands",async()=>{
    const bare=await fixture(WORLD_TOP_CPLANE,true);
    await bare.tool.explicit("Scale1D","1.79");
    expect(bare.calls[0]).toMatchObject({command:{type:"transform_batch",targets:[{kind:"entity",id:"body"},{kind:"entity",id:"line"}],transform:{kind:"scale",factors:{x:1.79,y:1,z:1}}}});

    const named=await fixture(WORLD_TOP_CPLANE,true);
    await named.tool.explicit("Scale1D","Factor=1.79 Axis=X");
    expect(named.calls[0]).toMatchObject({command:{type:"transform_batch",transform:{kind:"scale",factors:{x:1.79,y:1,z:1}}}});

    const oblique=await fixture(WORLD_TOP_CPLANE,true);
    await oblique.tool.explicit("Scale1D","Factor=1.79 Axis=1,1,0 Copy=Yes");
    expect(oblique.calls[0]).toMatchObject({command:{type:"copy_batch",transform:{kind:"scale_axis",factor:1.79}}});

    const threePt=await fixture(WORLD_TOP_CPLANE,true);
    await threePt.tool.explicit("Scale1D","0,0,0 1000,0,0 1790,0,0");
    expect(threePt.calls[0]).toMatchObject({command:{type:"transform_batch",transform:{kind:"scale_reference",axes:[true,false,false],reference_length:1,target_length:1.79}}});

    const s=await fixture(WORLD_TOP_CPLANE,true);
    await s.tool.explicit("Scale","1.5");
    expect(s.calls[0]).toMatchObject({command:{type:"transform_batch",transform:{kind:"scale",factors:{x:1.5,y:1.5,z:1.5}}}});

    const s2=await fixture(WORLD_TOP_CPLANE,true);
    await s2.tool.explicit("Scale2D","1.5");
    expect(s2.calls[0]).toMatchObject({command:{type:"transform_batch",transform:{kind:"scale",factors:{x:1.5,y:1.5,z:1}}}});
  });

  it("rejects invalid, zero, and negative Scale1D inputs without mutating geometry",async()=>{
    for(const raw of ["0","-2","Factor=0 Axis=X","Factor=2 Axis=0,0,0","0,0,0 0,0,0 1,0,0","Factor=2 Unknown=1"]){
      const f=await fixture(WORLD_TOP_CPLANE,true);
      await f.tool.explicit("Scale1D",raw);
      expect(f.calls).toEqual([]);
      expect(f.report).toHaveBeenCalled();
    }
  });

  it("routes Move with Copy=Yes and mm suffix through copy_batch instead of in-place move_mm",async()=>{
    const f=await fixture(WORLD_TOP_CPLANE,true);
    f.tool.start("Move");
    f.tool.text("Copy=Yes",[0,0,0]);
    await f.tool.point([0,0,0],f.source());
    await f.tool.text("500mm",[1,0,0]);
    await vi.waitFor(()=>expect(f.calls).toHaveLength(1));
    expect(f.calls[0]).toMatchObject({
      command:{type:"copy_batch",transform:{kind:"move",world_displacement:{x:0.5,y:0,z:0}}},
    });
  });
});

function completeTextPreviewFixture(){
  const vector=(x:number,y:number,z:number)=>({x,y,z});
  const placement={origin:vector(0,0,0),x_axis:vector(1,0,0),y_axis:vector(0,1,0),normal:vector(0,0,1)};
  const peek=vi.fn(async (lease:ExactAuthoringLeaseV2,command:M2Command):Promise<M2Ghost>=>({lease,bodies:[],points:[],curves:[{
    entityId:command.type==="copy_batch"?(command.copies as {destination:{entity_id:string}}[])[0].destination.entity_id:"line",
    representation:"line",placement,positions:[[0,0,0],[2,0,0]],
  }]}));
  const paint=vi.fn<(ghost:(M2Ghost&PreviewFrameV2)|undefined)=>void>();
  const frame=()=>paint.mock.lastCall?.[0];
  return {peek,paint,frame};
}

describe("complete exact text transforms",()=>{
  it.each([
    ["Move","Delta=2m,-0.4m,0.3m"], ["Copy","Delta=2m,-0.4m,0.3m"],
    ["Rotate","Angle=35 Center=0,0,0 Axis=0,0,1"], ["Rotate3D","Angle=35 Center=0,0,0 Axis=1,2,3"],
    ["Mirror","Point=0,0,0 Normal=1,0,0 Copy=No"], ["Scale","Factor=1.5 Center=0,0,0"],
    ["Scale1D","Factor=1.7 Center=0,0,0 Axis=1,1,0"], ["Scale2D","Factor=1.5 Center=0,0,0"],
    ["ScaleNU","Factors=1.5,2,0.8 Center=0,0,0"],
  ])("%s waits for the actual native frame then writes the identical command once without another Enter",async(name,args)=>{
    const g=completeTextPreviewFixture(),f=await fixture(WORLD_TOP_CPLANE,false,g);
    f.selectCurve();const edit=f.tool.explicit(name,args);
    await vi.waitFor(()=>expect(g.frame()?.rendered).toBeDefined());
    expect(f.calls).toEqual([]);expect(f.session).toBeNull();
    g.frame()!.rendered!();await edit;
    expect(g.peek).toHaveBeenCalledOnce();expect(f.calls.map(r=>r.op)).toEqual(["execute","read"]);
    expect(f.calls[0].command).toEqual(g.peek.mock.calls[0][1]);
    expect(g.frame()).toBeUndefined();
  });

  it("completes the already interpreted world packet when a pane or CPlane changes before its first frame",async()=>{
    const g=completeTextPreviewFixture(),f=await fixture(WORLD_TOP_CPLANE,false,g);
    f.selectCurve();const edit=f.tool.explicit("Rotate","Angle=45 Center=0,0,0 Axis=0,0,1");
    await vi.waitFor(()=>expect(g.frame()?.rendered).toBeDefined());
    const native=g.frame();f.changePlane();f.tool.reconcile();
    expect(g.frame()).toBe(native);native!.rendered!();await edit;
    expect(f.calls.map(r=>r.op)).toEqual(["execute","read"]);
    expect(f.calls[0].command).toEqual(g.peek.mock.calls[0][1]);
  });

  it("accepts the original full text when a certified native result is outside the viewport",async()=>{
    const g=completeTextPreviewFixture(),f=await fixture(WORLD_TOP_CPLANE,false,g);
    f.selectCurve();const edit=f.tool.explicit("Move","Delta=15m,0,0");
    await vi.waitFor(()=>expect(g.frame()?.frameUnavailable).toBeDefined());
    expect(f.calls).toEqual([]);g.frame()!.frameUnavailable!();await edit;
    expect(f.calls.map(r=>r.op)).toEqual(["execute","read"]);
  });

  it("keeps existing valid writes usable if a native preview cannot be presented, but Escape retires pending writes",async()=>{
    const g=completeTextPreviewFixture(),f=await fixture(WORLD_TOP_CPLANE,false,g);
    f.selectCurve();const edit=f.tool.explicit("Move","Delta=2m,0,0");
    await vi.waitFor(()=>expect(g.frame()?.rendered).toBeDefined());
    const first=g.frame()!;f.tool.cancel();first.rendered!();await edit;
    expect(f.calls).toEqual([]);
    const off=await fixture(WORLD_TOP_CPLANE,false,{...g,peek:async()=>undefined});off.selectCurve();
    await off.tool.explicit("Move","Delta=2m,0,0");expect(off.calls.map(r=>r.op)).toEqual(["execute","read"]);
  });

  it("reads native stationary subsets but requires the entire actual copied destination set",()=>{
    const transform={kind:"scale",world_pivot:{x:0,y:0,z:0},factors:{x:2,y:2,z:2}};
    const targets=[{kind:"entity",id:"moving"},{kind:"entity",id:"stationary"}];
    const plan=m2PreviewPlan({type:"transform_batch",targets,transform})!;
    expect(m2PreviewIds(plan,{upserted:["moving"],removed:[]})).toEqual(["moving"]);
    const copies=targets.map((source,i)=>({source,destination:{kind:"entity",entity_id:"copy-"+i,object_id:null}}));
    const copy=m2PreviewPlan({type:"copy_batch",copies,transform})!;
    const expected=m2PreviewIds(copy,{removed:[],upserted:["copy-1","copy-0"]})!;
    expect(expected).toEqual(["copy-1","copy-0"]);
    expect(m2PreviewRows(copy,expected,expected.map(entityId=>({entityId,display:{kind:"curve",status:"ready"}})))).toBe(true);
    expect(m2PreviewIds(copy,{removed:[],upserted:["copy-1"]})).toBeUndefined();
  });
});

it.each([["face","body"],["edge","curve"],["vertex","point"]] as const)("certifies only the native %s copy output", (sourceKind,displayKind)=>{
  const source={kind:sourceKind,body:"original",[sourceKind]:"source-id"};
  for(const type of ["extract_subobject","copy_transform_subobject"]){
    const plan=m2PreviewPlan({type,source,output_id:"new-copy"})!;
    const ids=m2PreviewIds(plan,{upserted:["new-copy"],removed:[]})!;
    expect(ids).toEqual(["new-copy"]);
    expect(m2PreviewRows(plan,ids,[{entityId:"new-copy",display:{kind:displayKind,status:"ready"}}])).toBe(true);
    expect(m2PreviewIds(plan,{upserted:["original"],removed:[]})).toBeUndefined();
    expect(m2PreviewIds(plan,{upserted:["new-copy"],removed:["original"]})).toBeUndefined();
  }
});

it("undoes an uncommitted mixed Copy station, updates its ghost, and writes only remaining stations",async()=>{
  const f=await fixture(WORLD_TOP_CPLANE,true);
  f.tool.start("Copy");
  await f.tool.point([0,0,0],f.source());
  await f.tool.point([3,0,0],f.source());
  await f.tool.point([4,1,0],f.source());
  const stale=f.source();
  expect(computeInteractivePreview(f.session!,[0,8,0],[]).exactCopyGhost?.picked).toHaveLength(3);
  f.tool.text("Undo",[0,8,0]);
  expect(f.session?.pickedPoints).toEqual([[0,0,0],[3,0,0]]);
  expect(f.session?.canFinishWithEnter).toBe(true);
  expect(computeInteractivePreview(f.session!,[0,8,0],[]).exactCopyGhost?.picked).toHaveLength(2);
  await f.tool.point([9,9,0],stale);
  expect(f.session?.pickedPoints).toHaveLength(2);
  await f.tool.point([5,2,0],f.source());
  expect(f.calls).toEqual([]);
  f.tool.text("",[0,8,0]);
  await vi.waitFor(()=>expect(f.session).toBeNull());
  const writes=f.calls.filter(q=>q.op==="execute");
  expect(writes).toHaveLength(1);
  expect(writes[0].command).toMatchObject({type:"array_batch",
    pattern:{kind:"translations",world_displacements:[{x:3,y:0,z:0},{x:5,y:2,z:0}]}});
});

it("cannot publish a draft with no stations after the last native Copy station is removed",async()=>{
  const f=await fixture();
  f.tool.start("Copy");
  await f.tool.point([0,0,0],f.source());
  await f.tool.point([1,0,0],f.source());
  f.tool.text("u",[0,3,0]);
  expect(f.session?.pickedPoints).toEqual([[0,0,0]]);
  expect(f.session?.canFinishWithEnter).toBe(false);
  f.tool.text("",[0,3,0]);
  expect(f.session?.stepIndex).toBe(1);expect(f.calls).toEqual([]);expect(f.copies).not.toHaveBeenCalled();
  f.tool.text("Undo",[0,3,0]);
  expect(f.session?.pickedPoints).toEqual([]);expect(f.session?.stepIndex).toBe(0);
});

it("does not remove the already-written station in ordinary Copy",()=>{
  const start=startInteractiveSession("Copy",{},["mesh"]);
  const first=applyInteractivePoint(start,[0,0,0],"Default",[]).session!;
  const placed=applyInteractivePoint(first,[1,0,0],"Default",[]);
  expect(placed.transformAction).toMatchObject({kind:"copy",translate:[1,0,0]});
  const undo=applyInteractiveTextInput(placed.session!,"u",[0,0,0],"Default",[]);
  expect(undo.session?.pickedPoints).toEqual([[0,0,0],[1,0,0]]);
  expect(undo.logMessage).toContain("already placed");
});
