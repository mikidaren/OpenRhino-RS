import {describe,it,expect,vi} from "vitest";
import {createExactSubdToolV2,formatSubdConversionQualityV2} from "./exactSubdToolV2";
import type {M2ToolPorts} from "./m2ToolPortsV2";
import type {KernelDisplayPlacementV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {EditHit} from "./orderedExactEditV2";
const chart:KernelDisplayPlacementV2={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const hit=(id:string,kind:EditHit["kind"]="curve",component?:EditHit["component"]):EditHit=>({id,kind,component,owns:()=>true});
const tick=()=>new Promise<void>(resolve=>setTimeout(resolve,0));
function fixture(selected:EditHit[]=[],components:EditHit[]=[]){
  const lease={documentId:"doc",revision:7};let session:ReturnType<M2ToolPorts["session"]>=null;
  const peek=vi.fn(async(_lease:Parameters<M2ToolPorts["peek"]>[0],_command:Parameters<M2ToolPorts["peek"]>[1],_refused?:Parameters<M2ToolPorts["peek"]>[2])=>({lease,bodies:[],curves:[],points:[]}));
  const execute=vi.fn(async()=>({kind:"published"})),paint=vi.fn();
  const ports:M2ToolPorts={current:()=>lease,selected:()=>selected,selectedComponents:()=>components,clear:vi.fn(),mint:()=>"native",
    session:()=>session,setSession:s=>{session=s;},peek,paint,execute,report:vi.fn()};
  const view={...lease,caches:["subd","other"].map(bodyId=>({bodyId,bodyClass:bodyId==="subd"?"subd":"brep"})),unavailable:[],undoDepth:7,redoDepth:0} as unknown as KernelReadProjectionV2;
  return {lease,peek,execute,paint,ports,tool:createExactSubdToolV2(ports,()=>view),session:()=>session!};
}
describe("native SubD workbench tool",()=>{
  it("picks a rotated-plane footprint with native hover preview and a single commit",async()=>{
    const f=fixture(),rot={...chart,x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0}};
    f.tool.start("SubDPlane","UCount=3 VCount=5","mm",rot);
    f.session().exactCurveConstruction!.point([2,3,1]);
    f.session().exactCurveConstruction!.hover!([-4,8,1]);await tick();
    const op={op:"plane",placement:{...rot,origin:{x:2,y:3,z:1}},width:5,depth:6,u_count:3,v_count:5,flat:false};
    expect(f.peek.mock.lastCall?.[1]).toEqual({type:"extra_subd_op",op,output_prefix:"native"});
    expect(f.execute).not.toHaveBeenCalled();
    f.session().exactCurveConstruction!.point([-4,8,1]);await f.tool.finish();
    expect(f.execute).toHaveBeenCalledTimes(1);
  });
  it.each([["SubDBox",{op:"box",width:2,depth:3,height:4,x_count:2,y_count:2,z_count:2,flat:false}],
    ["SubDCylinder",{op:"cylinder",radius:2,height:4,radial_count:12,height_count:2,cap:true,flat:false}]])("native %s takes footprint then signed height",async(name,expected)=>{
    const f=fixture();f.tool.start(name,"","m",chart);
    f.session().exactCurveConstruction!.point([0,0,0]);
    f.session().exactCurveConstruction!.point(name==="SubDBox"?[2,3,0]:[2,0,0]);
    expect(f.session().pickConstraint.kind).toBe("surface-distance");
    f.session().exactCurveConstruction!.point([-2,-3,-4]);
    await f.tool.finish();expect(f.execute).toHaveBeenCalledWith(f.lease,expect.objectContaining({op:expect.objectContaining(expected)}));
  });
  it("native sphere accepts a numeric radius override and cancels without a write",async()=>{
    const f=fixture();f.tool.start("SubDSphere","","mm",chart);f.session().exactCurveConstruction!.point([0,0,2]);
    f.tool.text("Radius=1200mm");await tick();
    expect(f.peek.mock.lastCall?.[1]).toMatchObject({op:{op:"sphere",radius:1.2}});
    f.tool.cancel();expect(f.paint).toHaveBeenLastCalledWith(undefined);expect(f.execute).not.toHaveBeenCalled();
  });
  it("Revolve postselects native profile, confirms, and captures axis and sweep",async()=>{
    const f=fixture();f.tool.start("SubDRevolve","","m",chart);
    expect(f.session().exactTransformPostSelect?.()).toBe(true);f.tool.pickGroup!([hit("profile")],"replace");await f.tool.finish();
    f.session().exactCurveConstruction!.point([1,2,3]);f.session().exactCurveConstruction!.point([1,2,7]);f.tool.text("Sweep=180");
    await f.tool.finish();expect(f.execute).toHaveBeenCalledWith(f.lease,expect.objectContaining({op:expect.objectContaining({op:"revolve",source:"profile",axis_start:{x:1,y:2,z:3},axis_end:{x:1,y:2,z:7},sweep:Math.PI})}));
  });
  it("Loft uses real ordered curve selections and seam controls",async()=>{
    const f=fixture();f.tool.start("SubDLoft","","m",chart);f.tool.pick(hit("first"));f.tool.pick(hit("second"));f.tool.text("Seam=0.25");f.tool.text("Flip=Yes");
    await f.tool.finish();expect(f.execute).not.toHaveBeenCalled();await f.tool.finish();
    expect(f.execute).toHaveBeenCalledWith(f.lease,expect.objectContaining({op:expect.objectContaining({op:"loft",sections:[{source:"first",seam:0,flipped:false},{source:"second",seam:.25,flipped:true}]})}));
  });
  it("MultiPipe uses selected true curve IDs and radius, not fabricated cages",async()=>{
    const f=fixture([hit("rail-a"),hit("rail-b")]);f.tool.start("MultiPipe","Radius=250mm Cap=Yes","mm",chart);
    await f.tool.finish();expect(f.execute).toHaveBeenCalledWith(f.lease,expect.objectContaining({op:expect.objectContaining({op:"multi_pipe",sources:["rail-a","rail-b"],radius:.25,cap:true})}));
  });
  it.each([["OffsetSubD","Distance=-250mm",{op:"offset",sources:["subd"],distance:-.25}],["ToNURBS","DeleteInput=Yes",{op:"to_nurbs",sources:["subd"],delete_input:true}],["ToggleSubDDisplay","Flat=Yes",{op:"display",sources:["subd"],flat:true}]])("%s accepts native SubD roots without misrouting BRep",async(name,raw,op)=>{
    const f=fixture([hit("subd","body"),hit("other","body")]);f.tool.start(name,raw,"mm",chart);await f.tool.finish();
    expect(f.execute).toHaveBeenCalledWith(f.lease,expect.objectContaining({op:expect.objectContaining(op)}));
  });
  it("ExtractSrf SubD requires true selected face IDs and leaves ordinary extraction alone",async()=>{
    const f=fixture([], [hit("subd","body",{kind:"face",id:"f3"})]);
    expect(f.tool.start("ExtractSrf","","m",chart)).toBe(false);
    f.tool.start("ExtractSrf","_SubD","m",chart);await f.tool.finish();
    expect(f.execute).toHaveBeenCalledWith(f.lease,expect.objectContaining({op:expect.objectContaining({op:"extract",targets:[{body:"subd",face:"f3"}]})}));
  });
});

it("reports actual native approximation bounds in model units and accepts an unmet tolerance without an extra confirmation",async()=>{
  const f=fixture([hit("subd","body")]),view={...f.lease,caches:[{bodyId:"subd",bodyClass:"subd"}],unavailable:[],undoDepth:7,redoDepth:0} as unknown as KernelReadProjectionV2;
  const quality=vi.fn(async()=>[{sourceBody:"subd",quality:{source_faces:6,exact_regular_faces:4,exact_sharp_planar_faces:0,exact_sharp_bilinear_faces:0,exact_affine_grid_faces:0,approximated_source_faces:2,approximation_upper_m:.00065,roundoff_upper_m:.000001,tolerance_m:.0005,tolerance_reached:false,coverage:[]}}]);
  const tool=createExactSubdToolV2(f.ports,()=>view,quality);
  tool.start("ToNURBS","Tolerance=0.5mm","mm",chart);
  await tick();
  expect(quality).toHaveBeenCalledTimes(1);
  expect(f.ports.report).toHaveBeenCalledWith("info",expect.stringContaining("4 regular exact / 0 sharp planar exact / 0 sharp bilinear exact / 0 affine grid exact / 2 fitted"));
  expect(f.ports.report).toHaveBeenCalledWith("info",expect.stringContaining("0.65 mm"));
  expect(f.ports.report).toHaveBeenCalledWith("info",expect.stringContaining("tolerance not reached"));
  expect(f.execute).not.toHaveBeenCalled();
  await tool.finish();expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.ports.report).toHaveBeenCalledWith("result",expect.stringContaining("tolerance not reached"));
});

it("reports a six-panel fully sharp SubD box as entirely exact with no fitted approximation",()=>{
  const summary=formatSubdConversionQualityV2([{sourceBody:"box",quality:{
    source_faces:6,exact_regular_faces:0,exact_sharp_planar_faces:6,exact_sharp_bilinear_faces:0,exact_affine_grid_faces:0,approximated_source_faces:0,
    approximation_upper_m:null,roundoff_upper_m:1e-12,tolerance_m:1e-9,tolerance_reached:true,coverage:[]
  }}],"mm");
  expect(summary).toContain("6 sharp planar exact / 0 sharp bilinear exact / 0 affine grid exact / 0 fitted source faces");
  expect(summary).toContain("no fitted approximation");
  expect(summary).toContain("tolerance reached");
});

it("reports a warped sharp quad as exact bilinear without claiming it is planar",()=>{
  const summary=formatSubdConversionQualityV2([{sourceBody:"warped",quality:{
    source_faces:1,exact_regular_faces:0,exact_sharp_planar_faces:0,exact_sharp_bilinear_faces:1,exact_affine_grid_faces:0,approximated_source_faces:0,
    approximation_upper_m:null,roundoff_upper_m:1e-12,tolerance_m:1e-9,tolerance_reached:true,coverage:[]
  }}],"mm");
  expect(summary).toContain("0 sharp planar exact / 1 sharp bilinear exact / 0 affine grid exact / 0 fitted source faces");
  expect(summary).toContain("no fitted approximation");
});

it("reports all 24 default box affine-grid panels as exact without approximation",()=>{
  const summary=formatSubdConversionQualityV2([{sourceBody:"grid-box",quality:{
    source_faces:24,exact_regular_faces:0,exact_sharp_planar_faces:0,exact_sharp_bilinear_faces:0,exact_affine_grid_faces:24,approximated_source_faces:0,
    approximation_upper_m:null,roundoff_upper_m:1e-12,tolerance_m:1e-9,tolerance_reached:true,coverage:[]
  }}],"mm");
  expect(summary).toContain("24 affine grid exact / 0 fitted source faces");
  expect(summary).toContain("tolerance reached");
});
