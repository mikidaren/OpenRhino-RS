import {describe,expect,it,vi} from "vitest";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {describeSelectionContextV2,type SelectionContextPortsV2} from "./exactSelectionContextV2";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {bindExactSubobjectEditV2} from "./exactSubobjectEditV2";

const lease={documentId:"public-doc",revision:4},reply={...lease,nativeWindowFocus:"verified",nativeFocus:"unavailable",selectionStatus:"unavailable",selectionGeneration:null,planeGeneration:null};
const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const body={kind:"body",status:"ready",placement,positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2],edges:[[0,0,0],[1,0,0]],triangleFaceIds:["native-face"],edgeSegmentIds:["native-edge"]};
function setup(graph?:KernelReadProjectionV2["documentGraph"]){
  const view=projectKernelReadReplyV2({...lease,ok:true,protocolVersion:2,result:{op:"read",undoDepth:2,redoDepth:1,views:[{entityId:"native-body",display:body},{entityId:"native-point",display:{kind:"point",status:"ready",point:{x:1,y:2,z:3}}},
      {entityId:"native-curve",display:{kind:"curve",status:"ready",representation:"line",placement,positions:[[0,0,0],[1,1,0]]}}]}},lease)!;
  const start=graph?{...view,documentGraph:graph}:view;
  const live={view:start,owner:{controller:{canSave:()=>true}},session:{}};
  const picks=createExactInteractionSelectionV2(),base=bindKernelViewportV2(start,()=>live.view);
  const binding={...base,...bindExactSubobjectEditV2(base,()=>live.view)};
  const ports:SelectionContextPortsV2={exactV2:{active:()=>live.owner,current:()=>live.view},exactPicks:picks,
    documentStore:{get session(){return live.session;},getKernelReadProjectionV2:()=>live.view},viewV2:binding,isTauri:true,blocked:()=>false};
  const hit=binding.resolveBody(start.caches[0])!;
  picks.body(start,{intent:"body",pick:hit});
  return {ports,live,picks,binding,hit,start};
}
describe("read-only selection context",()=>{
  it("sends only the document/revision and never promotes viewport IDs to native live selection",async()=>{
    const {ports}=setup(),read=vi.fn(async()=>reply);
    const text=await describeSelectionContextV2(ports,false,read);
    expect(read.mock.calls).toEqual([[{documentId:"public-doc",expectedRevision:4}]]);
    expect(text).toContain('"revision":4');expect(text).toContain('"undoDepth":2');expect(text).toContain('"viewportSelectionGeneration":1');
    expect(text).toContain('{"kind":"body","entityId":"native-body"}');expect(text).not.toContain("native-face");
    expect(text).toContain('"windowFocus":"verified","documentFocus":"unavailable"');
    expect(text).toContain("native focus is a host-read snapshot, not focus at display time");
    expect(text).toContain("native live selection unavailable");
  });
  it("requires both resident proof and the real projected entity for every member of a mixed selection",async()=>{
    const {ports,picks,start,binding,hit}=setup();
    const point={...lease,kind:"point" as const,entityId:"native-point"},curve={...lease,kind:"curve" as const,entityId:"native-curve"};
    binding.mintPointAuthority(point,()=>true);binding.mintCurveAuthority(curve,()=>true);
    picks.marquee(start,{bodies:[hit],curves:[curve],points:[point]},"replace");
    const text=await describeSelectionContextV2(ports,false,async()=>reply);
    for(const id of ["native-body","native-point","native-curve"])expect(text).toContain(id);
    const absent={...curve,entityId:"absent"};binding.mintCurveAuthority(absent,()=>true);
    picks.marquee(start,{bodies:[hit],curves:[absent]},"replace");
    expect(await describeSelectionContextV2(ports,false,async()=>reply)).not.toContain("native-body");
  });
  it("displays certified native edge ID rather than a triangle or segment ordinal",async()=>{
    const {ports,binding,picks,start}=setup();
    const edge=binding.resolve(start.caches[0],"edge",0)!;picks.components(start,[edge]);
    const text=await describeSelectionContextV2(ports,false,async()=>({...reply,nativeFocus:"verified",selectionGeneration:22,planeGeneration:8}));
    expect(text).toContain('"topologyId":"native-edge"');expect(text).toContain('"planeGeneration":8');
    expect(text).toContain("native live selection unavailable");
    picks.body(start,{intent:"subObject",pick:{...edge}});expect(await describeSelectionContextV2(ports,false,async()=>reply)).not.toContain("native-edge");
  });
  it.each(["selection ABA","same-ID owner replacement","same-ID session replacement","Undo revision","Redo revision","replacement projection","replacement viewport binding","becoming busy"])(
    "discards an in-flight result after %s",async(reason)=>{
      const {ports,live,picks,start,hit}=setup();let release!:()=>void;
      let bindingLive=true;
      const result=describeSelectionContextV2(ports,false,async()=>{await new Promise<void>(r=>{release=r;});return reply;},()=>bindingLive);
      if(reason==="replacement viewport binding")bindingLive=false;
      if(reason==="selection ABA"){picks.clear();picks.body(start,{intent:"body",pick:hit});}
      if(reason==="same-ID owner replacement")live.owner={controller:{canSave:()=>true}};
      if(reason==="same-ID session replacement")live.session={};
      if(reason==="Undo revision"||reason==="Redo revision")live.view={...start,revision:5,...(reason==="Undo revision"?{undoDepth:1,redoDepth:2}:{undoDepth:3,redoDepth:0})};
      if(reason==="replacement projection")live.view={...start};
      if(reason==="becoming busy")live.owner.controller.canSave=()=>false;
      release();expect(await result).toMatch(/result discarded/);expect(await result).not.toContain("native-body");
    });
  it("retired/foreign/reconstructed proofs and partial groups disclose no targets",async()=>{
    const {ports,picks,hit,start}=setup();
    picks.body(start,{intent:"body",pick:{...hit}});
    expect(await describeSelectionContextV2(ports,false,async()=>reply)).not.toContain("native-body");
    picks.marquee(start,{bodies:[hit],curves:[{...lease,kind:"curve",entityId:"forged"}]},"replace");
    expect(await describeSelectionContextV2(ports,false,async()=>reply)).not.toContain("native-body");
  });
  it.each(["locked","hidden","definition","parentLocked","rootBlocked"])("does not disclose a %s target",async(mode)=>{
    const color=[0,0,0,0] as const,layer={id:"parent",name:"Parent",parent:null,visible:true,locked:mode==="parentLocked",material:null,color,plot_color:color,plot_weight_mm:0,expanded:true};
    const {ports}=setup({status:"ready",unitSystem:0,metresPerUnit:1,layers:[layer,{...layer,id:"child",locked:false,parent:"parent"}],
      materials:[],groups:[],definitions:[],instances:[],definitionViews:[],sourceOmissions:[],
      objects:[{id:"obj",entityId:"native-body",name:"",owner:mode==="definition"?{kind:"definition",id:"block"}:{kind:"model"},
        mode:mode==="hidden"?"hidden":mode==="locked"?"locked":mode==="definition"?"definition_member":"normal",layer:"child",material:null,material_source:"layer"}]});
    ports.blocked=()=>mode==="rootBlocked";
    expect(await describeSelectionContextV2(ports,false,async()=>reply)).not.toContain("native-body");
  });
  it("omits IDs on refused or malformed host replies and does not call native IPC in the web app",async()=>{
    const {ports}=setup();
    for(const read of [async()=>{throw Error("staleDocumentOrRevision");},async()=>({...reply,revision:3}),async()=>({...reply,nativeFocus:"verified"}),
      async()=>({...reply,nativeWindowFocus:"unavailable"}),async()=>({...reply,selectionStatus:"verified"}),async()=>({...reply,selectionGeneration:2})])
      expect(await describeSelectionContextV2(ports,false,read)).not.toContain("native-body");
    const read=vi.fn();ports.isTauri=false;
    const result=await describeSelectionContextV2(ports,false,read);expect(read).not.toHaveBeenCalled();
    expect(result).toContain('"runtime":"web"');expect(result).toContain("native live selection unavailable");
    expect(result).not.toContain("host-read snapshot");
  });
});

it("validates and reports both ordered retained picks; never silently drops the previous target",async()=>{
  const {ports,binding,start,picks}=setup(),cache=start.caches[0];
  const edge=binding.resolve(cache,"edge",0)!,face=binding.resolve(cache,"face",0)!;
  picks.body(start,{intent:"subObject",previous:edge,pick:face});
  const report=()=>describeSelectionContextV2(ports,false,async()=>reply);
  expect(await report()).toMatch(/viewport picks 2: .*native-edge.*native-face/);
  picks.body(start,{intent:"subObject",previous:{...edge},pick:face});
  expect(await report()).not.toContain("native-face");
  picks.body(start,{intent:"subObject",previous:edge,pick:binding.resolve(cache,"edge",0)!});
  expect(await report()).toMatch(/viewport picks 1: .*native-edge/);
});

it.each(["blur","resize","pagehide"])("does not publish an old native-window observation after %s",async(type)=>{
  const {ports}=setup(),surface=new EventTarget();
  vi.stubGlobal("window",surface);
  try{
    let release!:()=>void;
    const result=describeSelectionContextV2(ports,false,async()=>{
      await new Promise<void>(done=>{release=done;});return reply;
    });
    surface.dispatchEvent(new Event(type));
    release();
    expect(await result).toContain("result discarded");
    expect(await result).not.toContain("native-body");
  }finally{vi.unstubAllGlobals();}
});

it.each(["nativeWindowNotFocused","nativeWindowChanged"])("explains the %s refusal without IDs",async(reason)=>{
  const {ports}=setup();
  const result=await describeSelectionContextV2(ports,true,async()=>{throw reason;});
  expect(result).toContain("重新聚焦再查询");expect(result).not.toContain("native-body");
});
