import {describe,expect,it,vi} from "vitest";
import {createWorkbenchFeaturePickerV2} from "./workbenchFeaturePickerV2";
import {parseWorkbenchExportV2} from "./workbenchExportOptionsV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {bindExactSubobjectEditV2} from "./exactSubobjectEditV2";
import {projectKernelReadReplyV2} from "./kernelReadProjectionV2";
import {findCommandSpec} from "../rhino/commands";

const lease={documentId:"ui-features",revision:8},xyz=(x:number,y:number,z:number)=>({x,y,z});
const display={kind:"body",status:"ready",placement:{origin:xyz(0,0,0),x_axis:xyz(1,0,0),y_axis:xyz(0,1,0),normal:xyz(0,0,1)},
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2,0,1,2],
  triangleFaceIds:["f1","f2"],edges:[[0,0,0],[1,0,0],[1,0,0],[1,1,0]],edgeSegmentIds:["e1","e2"]};
function session(){
  let current=lease,serial=0;
  const projection=projectKernelReadReplyV2({protocolVersion:2,ok:true,...lease,result:{op:"read",undoDepth:1,redoDepth:0,
    views:["A","B"].map(entityId=>({entityId,display}))}},lease)!;
  const owner=bindKernelViewportV2(projection,()=>current),sub=bindExactSubobjectEditV2(owner,()=>current);
  const execute=vi.fn(async(_lease:typeof lease,_command:object)=>({kind:"published",code:""})),report=vi.fn();
  const tool=createWorkbenchFeaturePickerV2({current:()=>current,owns:(p,i)=>sub.owns(p)&&(i==="body"?!!owner.bodyEditSelection(p):!owner.ownsBody(p)),
    execute,report,mintId:()=>"new-"+(++serial),language:()=>"en"});
  const target=(body:number,kind:"edge"|"face"|"body",index=0)=>kind==="body"?owner.resolveBody(projection.caches[body]!)!:sub.resolve(projection.caches[body]!,kind,index)!;
  return {tool,target,execute,report,expire:()=>{current={...lease,revision:9};}};
}
describe("exact workbench commands on current, minted view picks",()=>{
  it("retains only valid prior picks after an ineligible ray, but not after expiry or Escape",async()=>{
    const {tool,report,execute,target,expire}=session();
    tool.start("ShellWithOpenings","Thickness=25cm","m");
    const first=target(0,"face");tool.pick(first,"subObject");
    expect(tool.miss()).toBe(true);expect(report).toHaveBeenLastCalledWith("info",expect.stringMatching(/Previous picks kept.*\(1\)$/));
    expect(execute).not.toHaveBeenCalled();
    tool.pick(target(0,"face",1),"subObject");await tool.finish();
    expect(execute).toHaveBeenCalledWith(lease,{type:"shell_with_openings",body:"A",opening_faces:["f1","f2"],inward_thickness:.25});
    tool.start("DoorwayDifference","","m");tool.cancel();expect(tool.miss()).toBe(false);
    tool.start("DoorwayDifference","","m");tool.pick(target(0,"body"),"body");expire();
    expect(tool.miss()).toBe(false);expect(tool.active()).toBe(false);await tool.finish();
    expect(execute).toHaveBeenCalledTimes(1);
  });

  it("submits connected edge IDs in user order; ignores forged, duplicate and foreign-body hits",async()=>{
    const {tool,target,execute}=session();
    tool.start("FilletEdgeChain","Radius=250mm","m");
    const first=target(0,"edge",1),second=target(0,"edge");
    tool.pick({...first},"subObject");tool.pick(first,"subObject");tool.pick(target(1,"edge"),"subObject");tool.pick(first,"subObject");
    expect(await tool.finish()).toBe(true);expect(execute).not.toHaveBeenCalled();
    tool.pick(second,"subObject");await tool.finish();await tool.finish();
    expect(execute.mock.calls).toEqual([[lease,{type:"fillet_edge_chain",body:"A",edges:["e2","e1"],radius:.25,new_face:"new-1"}]]);
  });
  it("does not accept typed topology IDs, a whole-body handle as an edge, or stale picks",async()=>{
    const {tool,target,execute,expire}=session();
    tool.start("VariableFilletEdge","StartRadius=1 EndRadius=2 Edge=forged","m");expect(tool.active()).toBe(false);
    tool.start("VariableFilletEdge","StartRadius=1 EndRadius=2","m");
    tool.pick(target(0,"body"),"subObject");await tool.finish();expect(execute).not.toHaveBeenCalled();
    tool.pick(target(0,"edge"),"subObject");expire();await tool.finish();
    expect(tool.active()).toBe(false);expect(execute).not.toHaveBeenCalled();
  });
  it("submits variable-radius and open-shell requests with exact metres, never mesh mutations",async()=>{
    const {tool,target,execute}=session();
    tool.start("VariableFilletEdge","EndRadius=700mm StartRadius=100mm","m");tool.pick(target(1,"edge"),"subObject");await tool.finish();
    tool.start("ShellWithOpenings","Thickness=2cm","m");tool.pick(target(0,"face",1),"subObject");tool.pick(target(0,"face"),"subObject");await tool.finish();
    expect(execute.mock.calls).toEqual([[lease,{type:"variable_fillet_edge",target:{body:"B",edge:"e1"},start_radius:.1,end_radius:.7,new_face:"new-1"}],
      [lease,{type:"shell_with_openings",body:"A",opening_faces:["f2","f1"],inward_thickness:.02}]]);
  });
  it("keeps both split face operands and door body operands ordered and distinct, and Escape writes nothing",async()=>{
    const {tool,target,execute}=session();
    tool.start("SplitHeightfieldByPlane","","m");tool.pick(target(1,"face"),"subObject");tool.pick(target(1,"face",1),"subObject");
    await tool.finish();expect(execute).not.toHaveBeenCalled();tool.pick(target(0,"face",1),"subObject");await tool.finish();
    tool.start("DoorwayDifference","","m");tool.pick(target(0,"body"),"body");tool.pick(target(1,"body"),"body");tool.cancel();await tool.finish();
    tool.start("DoorwayDifference","","m");tool.pick(target(0,"body"),"body");tool.pick(target(1,"body"),"body");await tool.finish();
    expect(execute.mock.calls).toEqual([[lease,{type:"split_heightfield_by_plane",roof:{body:"B",face:"f1"},cutter:{body:"A",face:"f2"},outputs:["new-1","new-2"]}],
      [lease,{type:"boolean",operation:"difference",left:"A",right:"B"}]]);
  });
  it("reports actual kernel rejection without announcing success or retrying in a mesh owner",async()=>{
    const {tool,target,execute,report}=session();execute.mockResolvedValue({kind:"rejected",code:"UnsupportedGeometry"});
    tool.start("ShellWithOpenings","Thickness=25mm","m");tool.pick(target(0,"face"),"subObject");await tool.finish();
    expect(report).toHaveBeenLastCalledWith("error",expect.stringContaining("UnsupportedGeometry"));expect(execute).toHaveBeenCalledTimes(1);
  });
  it("keeps legacy catalog separate and only accepts supported exact formats/views",()=>{
    const exact={authority:"exactV2"} as const;
    for(const name of ["FilletEdgeChain","VariableFilletEdge","ShellWithOpenings","SplitHeightfieldByPlane","DoorwayDifference","ExportNative3DM","Make2DSVG","Make2DDXF"]){
      expect(findCommandSpec(name,undefined,exact)?.name).toBe(name);expect(findCommandSpec(name)).toBeNull();
    }
    expect(parseWorkbenchExportV2("ExportDXF","")).toEqual({format:"dxf",geometry:"model"});
    expect(parseWorkbenchExportV2("ExportCAD","")).toEqual({format:"dxf",geometry:"model"});
    expect(parseWorkbenchExportV2("ExportDXF","View=top")).toBeUndefined();
    expect(parseWorkbenchExportV2("Export3DM","version=7")).toEqual({format:"3dm",version:7});
    expect(parseWorkbenchExportV2("ExportNative3DM","")).toEqual({format:"3dm",version:8});
    expect(parseWorkbenchExportV2("Make2D","Format=DXF View=Front")).toEqual({format:"dxf",view:"front"});
    expect(parseWorkbenchExportV2("Make2DSVG","")).toEqual({format:"svg",view:"top"});
    for(const [name,raw] of [["Make2D","View=Perspective"],["Make2D","View=top View=left"],["Export3DM","Path=other"],["Make2DDXF","Format=SVG"]])
      expect(parseWorkbenchExportV2(name!,raw!)).toBeUndefined();
  });
});
