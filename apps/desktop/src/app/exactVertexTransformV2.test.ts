import {describe,it,expect,vi} from "vitest";
import {bindExactSubobjectEditV2} from "./exactSubobjectEditV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {createExactMoveAppToolV2} from "./exactMoveAppToolV2";
import {resolveExactSubobjectSelectionV2} from "./exactTransformGestureV2";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {M2Ghost,M2Command} from "./m2ToolPortsV2";
import type {PreviewFrameV2} from "./splitResultPreviewV2";
import type {InteractiveSessionState} from "../types/blueprint";
const placement={origin:{x:5,y:6,z:7},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const lease={documentId:"vdoc",revision:3};
const view:KernelReadProjectionV2={...lease,undoDepth:3,redoDepth:0,unavailable:[],caches:[{bodyId:"box",placement,
  positions:[[0,0,0],[2,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],triangleFaceIds:["face"],
  edges:[[0,0,0],[2,0,0]],edgeSegmentIds:["edge"],topologyVertices:[{id:"v9",position:[2,0,0]}]}]};
function fixture(withPreview=false){
  const owner={},frame={...lease,cplane:WORLD_TOP_CPLANE,owner,viewportGeneration:1};
  const base=bindKernelViewportV2(view,()=>lease);
  const binding={...base,...bindExactSubobjectEditV2(base,()=>lease)};
  const pick=binding.resolve(view.caches[0],"vertex",0);
  expect(pick).toMatchObject({kind:"vertex",bodyId:"box",id:"v9"});
  const selection={view,body:{intent:"subObject" as const,pick:pick!}};
  let session:InteractiveSessionState|null=null;
  const execute=vi.fn(async()=>({kind:"published" as const,revision:4}));
  const paint=vi.fn<(ghost:(M2Ghost&PreviewFrameV2)|undefined)=>void>();
  const peek=vi.fn(async (_:typeof lease,command:M2Command):Promise<M2Ghost>=>({lease,bodies:[],curves:[],
    points:[{entityId:String(command.output_id),point:{x:0,y:7,z:0}}]}));
  const tool=createExactMoveAppToolV2(()=>({read:()=>({frame,binding,selection,units:"m"}),readFrame:()=>frame,
    readSession:()=>session,setSession:s=>{session=s;},observe:()=>()=>{},execute,report:vi.fn(),
    ...(withPreview?{alignPreview:{paint,peek}}:{})}));
  return {tool,selection,pick:pick!,binding,execute,paint,peek,frame:()=>paint.mock.lastCall?.[0],
    source:()=>({session:session!,frame:session!.viewportPointFrame!,generation:frame.viewportGeneration})};
}
describe("native vertex command routing",()=>{
  it("uses the published vertex position, rejecting a cloned pick",()=>{
    const {binding,pick,selection}=fixture();
    expect(resolveExactSubobjectSelectionV2(selection,binding)).toMatchObject({target:{kind:"vertex",body:"box",vertex:"v9"},center:[7,6,7]});
    expect(resolveExactSubobjectSelectionV2({...selection,body:{intent:"subObject",pick:{...pick}}},binding)).toBeUndefined();
  });
  it.each([["Move","Delta=1,2,3","move"],["Rotate","Angle=90 Center=0,0,0 Axis=0,0,1","rotate"],["Scale","Factor=2 Center=0,0,0","scale"]])("%s forwards exactly one edit on the native vertex",async(name,args,kind)=>{
    const f=fixture();await f.tool.explicit(name,args);
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(lease,{type:"transform_subobject",target:{kind:"vertex",body:"box",vertex:"v9"},transform:expect.objectContaining({kind})});
  });
  it("extracts a native point, not a body or curve",async()=>{
    const f=fixture();await f.tool.explicit("Copy","Delta=1,2,3");
    expect(f.execute).toHaveBeenCalledWith(lease,{type:"extract_subobject",source:{kind:"vertex",body:"box",vertex:"v9"},
      output_id:expect.stringMatching(/^pt_/),world_displacement:{x:1,y:2,z:3}});
  });
});

describe("atomic native transformed subobject copy",()=>{
  it.each([
    ["Rotate3D","Angle=90 Center=0,0,0 Axis=0,0,1","rotate"],
    ["Mirror","Point=0,0,0 Normal=1,0,0","mirror"],
    ["Scale1D","Factor=2 Center=0,0,0 Axis=X","scale"],
    ["Scale2D","Factor=2 Center=0,0,0","scale"],
  ])("%s with Copy=Yes draws and submits one identical exact command",async(name,args,kind)=>{
    const f=fixture(true), edit=f.tool.explicit(name,args+" Copy=Yes");
    await vi.waitFor(()=>expect(f.frame()?.rendered).toBeDefined());
    expect(f.execute).not.toHaveBeenCalled();
    const command=f.peek.mock.calls[0]![1];
    expect(command).toMatchObject({type:"copy_transform_subobject",source:{kind:"vertex",body:"box",vertex:"v9"},
      output_id:expect.stringMatching(/^pt_/),transform:{kind:expect.stringContaining(kind)}});
    expect(command).not.toHaveProperty("world_displacement");
    f.frame()!.rendered!();
    await edit;
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(lease,command);
    expect(f.frame()).toBeUndefined();
  });
  it("interactive Rotate3D Copy draws and submits the same native packet",async()=>{
    const f=fixture(true);
    f.tool.start("Rotate3D",{Copy:"Yes"});
    await f.tool.point([0,0,0],f.source());
    await f.tool.point([0,0,1],f.source());
    await f.tool.point([1,0,0],f.source());
    const edit=f.tool.point([0,1,0],f.source());
    await vi.waitFor(()=>expect(f.frame()?.rendered).toBeDefined());
    expect(f.execute).not.toHaveBeenCalled();
    const command=f.peek.mock.calls[0]![1];
    expect(command).toMatchObject({type:"copy_transform_subobject",transform:{kind:"rotate",quarter_turns:1}});
    f.frame()!.rendered!();
    await edit;
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(lease,command);
  });
  it("Escape retires the uncommitted copy before a frame",async()=>{
    const f=fixture(true), edit=f.tool.explicit("Rotate3D","Angle=90 Center=0,0,0 Axis=0,0,1 Copy=Yes");
    await vi.waitFor(()=>expect(f.frame()?.rendered).toBeDefined());
    f.tool.cancel();
    await edit;
    expect(f.execute).not.toHaveBeenCalled();
  });
});
