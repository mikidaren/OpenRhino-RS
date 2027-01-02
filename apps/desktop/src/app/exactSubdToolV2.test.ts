import {describe,it,expect,vi} from "vitest";
import {createExactSubdToolV2,formatSubdConversionQualityV2} from "./exactSubdToolV2";
import type {M2ToolPorts} from "./m2ToolPortsV2";
import type {NativeSubdQualityV2} from "./nativeSubdQualityV2";
import type {KernelDisplayPlacementV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {EditHit} from "./orderedExactEditV2";
const chart:KernelDisplayPlacementV2={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const hit=(id:string,kind:EditHit["kind"]="curve",component?:EditHit["component"]):EditHit=>({id,kind,component,owns:()=>true});
const tick=()=>new Promise<void>(resolve=>setTimeout(resolve,0));
function fixture(selected:EditHit[]=[],components:EditHit[]=[],displayModes:Record<string,boolean>={}){
  const lease={documentId:"doc",revision:7};let session:ReturnType<M2ToolPorts["session"]>=null;
  const peek=vi.fn(async(_lease:Parameters<M2ToolPorts["peek"]>[0],_command:Parameters<M2ToolPorts["peek"]>[1],_refused?:Parameters<M2ToolPorts["peek"]>[2])=>({lease,bodies:[],curves:[],points:[]}));
  const execute=vi.fn(async()=>({kind:"published"})),paint=vi.fn();
  const ports:M2ToolPorts={current:()=>lease,selected:()=>selected,selectedComponents:()=>components,clear:vi.fn(),mint:()=>"native",
    session:()=>session,setSession:s=>{session=s;},peek,paint,execute,report:vi.fn()};
  const view={...lease,caches:[...new Set(["subd","other",...Object.keys(displayModes)])].map(bodyId=>({
    bodyId,bodyClass:bodyId==="subd"||bodyId in displayModes?"subd":"brep",subdFlat:displayModes[bodyId],
  })),unavailable:[],undoDepth:7,redoDepth:0} as unknown as KernelReadProjectionV2;
  return {lease,view,peek,execute,paint,ports,tool:createExactSubdToolV2(ports,()=>view),session:()=>session!};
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
  it.each([3.4,-3.4])("honors typed non-unit world SubDCylinder Axis with signed height %s",async(height)=>{
    const f=fixture(),start={x:1.25,y:-.7,z:2.3};
    const rot={...chart,origin:{x:4,y:2,z:1},x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0}};
    f.tool.start("SubDCylinder",`Center=1250,-700,2300 Radius=1200mm Height=${height}m Axis=2,-3,6 Cap=No`,"mm",rot);
    expect(f.session().options.Axis).toBe("2,-3,6");
    await tick();
    const preview=f.peek.mock.lastCall?.[1];
    const op=preview?.op as {placement:KernelDisplayPlacementV2;radius:number;height:number;cap:boolean};
    const {origin,x_axis:x,y_axis:y,normal:n}=op.placement;
    expect([op.radius,op.height,op.cap]).toEqual([1.2,3.4,false]);
    expect([n.x,n.y,n.z]).toEqual([2/7,-3/7,6/7]);
    expect(origin.x).toBeCloseTo(start.x+Math.min(height,0)*n.x,13);
    expect(origin.y).toBeCloseTo(start.y+Math.min(height,0)*n.y,13);
    expect(origin.z).toBeCloseTo(start.z+Math.min(height,0)*n.z,13);
    expect(x.y).toBeGreaterThan(0);
    expect(x.y*y.z-x.z*y.y).toBeCloseTo(n.x,14);
    expect(x.z*y.x-x.x*y.z).toBeCloseTo(n.y,14);
    expect(x.x*y.y-x.y*y.x).toBeCloseTo(n.z,14);
    expect(f.execute).not.toHaveBeenCalled();
    await f.tool.finish();expect(f.execute).toHaveBeenCalledTimes(1);expect(f.execute).toHaveBeenCalledWith(f.lease,preview);
  });
  it("reprojects a picked rim and stationary height point when editing SubDCylinder Axis",async()=>{
    const f=fixture();
    f.tool.start("SubDCylinder","Center=1,2,3","m",chart);
    f.session().exactCurveConstruction!.point([4,2,3]);
    const cursor:[number,number,number]=[4,2,-1];
    f.session().exactCurveConstruction!.hover!(cursor);
    await tick();
    expect(f.peek.mock.lastCall?.[1].op).toMatchObject({radius:3,height:4});
    f.session().exactCurveConstruction!.text("Axis");
    f.session().exactCurveConstruction!.text("1,0,1");
    await tick();
    expect(f.peek).toHaveBeenCalledTimes(2);
    const q=Math.SQRT1_2,placement=(f.peek.mock.lastCall?.[1].op as {placement:KernelDisplayPlacementV2}).placement;
    const h=f.session().pickConstraint;
    expect(h.kind).toBe("surface-distance");
    if(h.kind!=="surface-distance")throw new Error("expected height stage");
    expect(h.axis[0]).toBeCloseTo(q,14);
    expect(h.axis[2]).toBeCloseTo(q,14);
    expect(h.basePoint[0]).toBeCloseTo(2.5,14);
    expect(h.basePoint[1]).toBeCloseTo(2,14);
    expect(h.basePoint[2]).toBeCloseTo(1.5,14);
    expect(placement.origin.x).toBeCloseTo(.5,14);
    expect(placement.origin.z).toBeCloseTo(2.5,14);
    const op=f.peek.mock.lastCall?.[1].op as {radius:number;height:number};
    expect(op.radius).toBeCloseTo(3*q,14);
    expect(op.height).toBeCloseTo(q,14);
    f.session().exactCurveConstruction!.point(cursor);
    await f.tool.finish();expect(f.execute).toHaveBeenCalledTimes(1);expect(f.execute).toHaveBeenCalledWith(f.lease,f.peek.mock.lastCall?.[1]);
  });
  it("keeps axis entry local, handles a CPlane-parallel X direction, and lets Esc discard it",async()=>{
    const f=fixture();
    f.tool.start("SubDCylinder","Center=1,2,3 Radius=2 Height=4 Axis=0,0,0","m",chart);
    expect(f.session().prompt).toMatch(/nonzero XYZ axis/);
    expect(f.session().canFinishWithEnter).toBe(false);
    await f.tool.finish();expect(f.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
    f.session().exactCurveConstruction!.text("Axis=1e-310,0,0");
    await tick();
    expect(f.peek.mock.lastCall?.[1].op).toMatchObject({placement:{
      origin:{x:1,y:2,z:3},x_axis:{x:0,y:1,z:0},y_axis:{x:0,y:0,z:1},normal:{x:1,y:0,z:0},
    }});
    f.session().exactCurveConstruction!.text("Axis=CPlane");
    await tick();
    expect(f.peek.mock.lastCall?.[1].op).toMatchObject({placement:{...chart,origin:{x:1,y:2,z:3}}});
    f.session().exactDocumentCancel!();expect(f.paint).toHaveBeenLastCalledWith(undefined);
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("native sphere accepts a numeric radius override and cancels without a write",async()=>{
    const f=fixture();f.tool.start("SubDSphere","","mm",chart);f.session().exactCurveConstruction!.point([0,0,2]);
    f.tool.text("Radius=1200mm");await tick();
    expect(f.peek.mock.lastCall?.[1]).toMatchObject({op:{op:"sphere",radius:1.2}});
    f.tool.cancel();expect(f.paint).toHaveBeenLastCalledWith(undefined);expect(f.execute).not.toHaveBeenCalled();
  });
  it.each([
    ["SubDPlane","UCount=4","u_count",4,false],
    ["SubDBox","XCount=4","x_count",4,true],
    ["SubDSphere","Segments=6","segments",6,false],
    ["SubDCylinder","RadialCount=8","radial_count",8,true],
  ] as const)("%s refreshes native preview on %s without moving the pointer",async(name,option,key,count,height)=>{
    const f=fixture(),base:[number,number,number]=[3,2,0];
    f.tool.start(name,"","m",chart);
    f.session().exactCurveConstruction!.point([0,0,0]);
    if(height)f.session().exactCurveConstruction!.point(base);
    const cursor:[number,number,number]=height?[3,2,-4]:base;
    f.session().exactCurveConstruction!.hover!(cursor);
    await tick();
    const before=f.peek.mock.lastCall?.[1].op;
    expect(before).toBeDefined();
    f.session().exactCurveConstruction!.text(option);
    await tick();
    expect(f.peek).toHaveBeenCalledTimes(2);
    expect(f.peek.mock.lastCall?.[1].op).toEqual({...before as object,[key]:count});
    expect(f.paint.mock.lastCall?.[0]).toBeDefined();
    expect(f.execute).not.toHaveBeenCalled();
    f.session().exactCurveConstruction!.point(cursor);
    await f.tool.finish();
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledWith(f.lease,f.peek.mock.lastCall?.[1]);
  });
  it("does not reuse a lost ray or a footprint sample as a height sample",async()=>{
    const f=fixture();
    f.tool.start("SubDBox","","m",chart);
    f.session().exactCurveConstruction!.point([0,0,0]);
    f.session().exactCurveConstruction!.hover!([3,2,8]);
    f.session().exactCurveConstruction!.point([3,2,0]);
    f.tool.text("XCount=4");
    await tick();
    expect(f.peek).not.toHaveBeenCalled();
    f.session().exactCurveConstruction!.hover!([3,2,4]);
    await tick();
    expect(f.peek.mock.lastCall?.[1].op).toMatchObject({height:4,x_count:4});
    f.session().exactCurveConstruction!.hoverInvalid!();
    f.tool.text("XCount=5");
    await tick();
    expect(f.peek).toHaveBeenCalledTimes(1);
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
    f.session().exactCurveConstruction!.hover!([3,2,6]);
    await tick();
    expect(f.peek.mock.lastCall?.[1].op).toMatchObject({height:6,x_count:5});
    f.tool.cancel();
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
    expect(f.execute).not.toHaveBeenCalled();
  });
  it.each(["miss and new sample","option change","Esc"] as const)("suppresses a native receipt superseded by %s",async(reason)=>{
    const f=fixture(),oldGhost={lease:f.lease,bodies:[],curves:[],points:[]};
    let release!:(ghost:typeof oldGhost)=>void;
    f.peek.mockImplementationOnce(()=>new Promise(resolve=>{release=resolve;}));
    f.tool.start("SubDPlane","","m",chart);
    f.session().exactCurveConstruction!.point([0,0,0]);
    f.session().exactCurveConstruction!.hover!([3,2,0]);
    await tick();
    expect(f.peek).toHaveBeenCalledTimes(1);
    if(reason==="miss and new sample"){
      f.session().exactCurveConstruction!.hoverInvalid!();
      f.session().exactCurveConstruction!.hover!([5,2,0]);
    }else if(reason==="option change")f.tool.text("UCount=4");
    else f.tool.cancel();
    release(oldGhost);
    await tick();
    expect(f.paint.mock.calls.some(([ghost])=>ghost===oldGhost)).toBe(false);
    if(reason==="Esc"){
      expect(f.peek).toHaveBeenCalledTimes(1);
      expect(f.paint).toHaveBeenLastCalledWith(undefined);
    }else{
      expect(f.peek).toHaveBeenCalledTimes(2);
      expect(f.peek.mock.lastCall?.[1].op).toMatchObject(reason==="option change"?{u_count:4,width:3}:{u_count:2,width:5});
      expect(f.paint.mock.lastCall?.[0]).toBeDefined();
    }
    expect(f.execute).not.toHaveBeenCalled();
  });
  it.each([
    ["SubDSphere",false,[3,2,0],[0,0,0]],
    ["SubDPlane",false,[3,2,0],[3,0,0]],
    ["SubDBox",true,[3,2,4],[3,2,0]],
    ["SubDCylinder",true,[3,2,4],[3,2,0]],
  ] as [string,boolean,[number,number,number],[number,number,number]][])(
    "%s cannot restore an old preview after the valid ray yields zero dimensions",async(name,hasBase,valid,zero)=>{
      const f=fixture(),stale={lease:f.lease,bodies:[],curves:[],points:[]};
      let release!:()=>void;
      f.peek.mockImplementationOnce(()=>new Promise(resolve=>{release=()=>resolve(stale);}));
      f.tool.start(name,"","m",chart);
      f.session().exactCurveConstruction!.point([0,0,0]);
      if(hasBase)f.session().exactCurveConstruction!.point([3,2,0]);
      f.session().exactCurveConstruction!.hover!(valid);
      await tick();
      expect(f.peek).toHaveBeenCalledOnce();
      f.session().exactCurveConstruction!.hover!(zero);
      expect(f.paint).toHaveBeenLastCalledWith(undefined);
      release();await tick();
      expect(f.paint.mock.calls.some(([ghost])=>ghost===stale)).toBe(false);
      expect(f.peek).toHaveBeenCalledOnce();
      f.session().exactCurveConstruction!.hover!(valid);
      await tick();
      expect(f.peek).toHaveBeenCalledTimes(2);
      expect(f.paint.mock.lastCall?.[0]).toBeDefined();
      expect(f.execute).not.toHaveBeenCalled();
    });
  it("keeps the zero-width ray so an explicit width can restore preview without pointer motion",async()=>{
    const f=fixture();
    f.tool.start("SubDPlane","","m",chart);
    f.session().exactCurveConstruction!.point([0,0,0]);
    f.session().exactCurveConstruction!.hover!([0,2,0]);
    await tick();
    expect(f.peek).not.toHaveBeenCalled();
    f.session().exactCurveConstruction!.text("Width=1m");
    await tick();
    expect(f.peek).toHaveBeenCalledOnce();
    expect(f.peek.mock.lastCall?.[1].op).toMatchObject({op:"plane",width:1,depth:2});
    expect(f.paint.mock.lastCall?.[0]).toBeDefined();
    expect(f.session().pickedPoints).toEqual([[0,0,0]]);
    expect(f.execute).not.toHaveBeenCalled();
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
  it.each([["Mode=Smooth",false],["Mode=Box",true],["Mode=Flat",true],["Flat=No",false],["Flat=Yes",true]] as const)(
    "matches explicit %s instead of toggling an already-matching native display",async(raw,flat)=>{
      const f=fixture([hit("subd","body")],[],{subd:flat});
      f.tool.start("ToggleSubDDisplay",raw,"m",chart);
      expect(f.session().options.Flat).toBe(flat?"Yes":"No");
      expect(f.session().canFinishWithEnter).toBe(true);
      await f.tool.finish();
      expect(f.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
      expect(f.ports.clear).not.toHaveBeenCalled();expect(f.tool.active()).toBe(false);
      expect(f.ports.report).toHaveBeenLastCalledWith("info",expect.stringContaining(flat?"already Flat":"already Smooth"));
    });
  it.each([["Mode=Smooth",false],["Mode=Box",true],["Flat=No",false],["Flat=Yes",true]] as const)(
    "previews and commits explicit %s for the whole mixed native selection once",async(raw,flat)=>{
      const f=fixture([hit("subd","body"),hit("neighbor","body"),hit("other","body")],[],{subd:true,neighbor:false});
      f.tool.start("ToggleSubDDisplay",raw,"m",chart);
      await tick();
      expect(f.peek).toHaveBeenCalledOnce();
      expect(f.peek.mock.lastCall?.[1].op).toEqual({op:"display",sources:["subd","neighbor"],flat});
      expect(f.execute).not.toHaveBeenCalled();
      await f.tool.finish();
      expect(f.execute).toHaveBeenCalledOnce();
      expect(f.execute).toHaveBeenCalledWith(f.lease,f.peek.mock.lastCall?.[1]);
    });
  it.each([[false,true],[true,false]] as const)("Tab toggles the selected display as a group (neighbor flat=%s)",async(neighbor,flat)=>{
    const f=fixture([hit("subd","body"),hit("neighbor","body")],[],{subd:true,neighbor});
    f.tool.start("SubDTab","","m",chart);
    await tick();expect(f.peek.mock.lastCall?.[1].op).toEqual({op:"display",sources:["subd","neighbor"],flat});
    await f.tool.finish();expect(f.execute).toHaveBeenCalledOnce();
  });
  it("restores a toggle after choosing a fixed mode during postselection",async()=>{
    const f=fixture([],[],{subd:false});
    f.tool.start("SubDDisplayToggle","Mode=Smooth","m",chart);
    f.tool.pick(hit("subd","body"));
    expect(f.session().options.Flat).toBe("No");
    expect(f.tool.text("Mode=Toggle")).toBe(true);
    expect(f.session().options.Flat).toBe("Yes");
    await f.tool.finish();expect(f.execute).not.toHaveBeenCalled();
    await f.tool.finish();
    expect(f.execute).toHaveBeenCalledWith(f.lease,expect.objectContaining({op:{op:"display",sources:["subd"],flat:true}}));
  });
  it("retires a delayed toggle ghost when the next fixed mode is already current",async()=>{
    const f=fixture([hit("subd","body")],[],{subd:false}),stale={lease:f.lease,bodies:[],curves:[],points:[]};
    let release!:()=>void;
    f.peek.mockImplementationOnce(()=>new Promise(resolve=>{release=()=>resolve(stale);}));
    f.tool.start("SubDTab","","m",chart);
    await tick();
    expect(f.peek).toHaveBeenCalledOnce();
    expect(f.tool.text("Mode=Smooth")).toBe(true);
    expect(f.paint).toHaveBeenLastCalledWith(undefined);
    await f.tool.finish();
    release();await tick();
    expect(f.paint.mock.calls.some(([ghost])=>ghost===stale)).toBe(false);
    expect(f.peek).toHaveBeenCalledOnce();
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("ExtractSrf SubD requires true selected face IDs and leaves ordinary extraction alone",async()=>{
    const f=fixture([], [hit("subd","body",{kind:"face",id:"f3"})]);
    expect(f.tool.start("ExtractSrf","","m",chart)).toBe(false);
    f.tool.start("ExtractSrf","_SubD","m",chart);await f.tool.finish();
    expect(f.execute).toHaveBeenCalledWith(f.lease,expect.objectContaining({op:expect.objectContaining({op:"extract",targets:[{body:"subd",face:"f3"}]})}));
  });
});

const oneSharpFace:NativeSubdQualityV2={sourceBody:"subd",quality:{
  source_faces:1,exact_regular_faces:0,exact_sharp_planar_faces:1,exact_sharp_bilinear_faces:0,exact_affine_grid_faces:0,
  approximated_source_faces:0,approximation_upper_m:null,roundoff_upper_m:1e-12,tolerance_m:1e-6,tolerance_reached:true,coverage:[],
}};
function deferredQuality(){
  let resolve!:(value:readonly NativeSubdQualityV2[])=>void,reject!:(reason:Error)=>void;
  const promise=new Promise<readonly NativeSubdQualityV2[]>((ok,no)=>{resolve=ok;reject=no;});
  return {promise,resolve,reject};
}

it.each(["success","failure"] as const)("Esc does not hold the next native SubD preview/confirmation for a late quality %s",async(outcome)=>{
  const f=fixture([], [hit("subd","body",{kind:"face",id:"f3"})]),old=deferredQuality();
  const quality=vi.fn((_v:KernelReadProjectionV2,_cmd:unknown,_signal?:AbortSignal)=>old.promise);
  const tool=createExactSubdToolV2(f.ports,()=>f.view,quality);
  tool.start("ExtractSrf","_SubD","m",chart);
  await tick();
  expect(quality).toHaveBeenCalledOnce();
  f.session().exactDocumentCancel?.();
  expect(f.paint).toHaveBeenLastCalledWith(undefined);
  expect(f.execute).not.toHaveBeenCalled();
  tool.start("SubDPlane","Width=3 Depth=2","m",chart);
  f.session().exactCurveConstruction!.point([2,3,4]);
  await tick();
  expect(f.peek.mock.lastCall?.[1].op).toMatchObject({op:"plane",width:3,depth:2});
  expect(quality.mock.lastCall?.[2]?.aborted).toBe(true);
  const next=f.peek.mock.lastCall?.[1];
  expect(f.paint.mock.lastCall?.[0]).toBeDefined();
  expect(f.execute).not.toHaveBeenCalled();
  await tool.finish();
  expect(f.execute.mock.calls).toEqual([[f.lease,next]]);
  const painted=f.paint.mock.calls.length;
  if(outcome==="success")old.resolve([oneSharpFace]);
  else old.reject(Error("obsolete quality transport"));
  await tick();
  expect(f.paint).toHaveBeenCalledTimes(painted);
  expect(f.paint).toHaveBeenLastCalledWith(undefined);
  expect(f.ports.report).not.toHaveBeenCalledWith("info",expect.stringContaining("ExtractSrf quality:"));
});

it("refreshes the same conversion's geometry on a stationary option change while obsolete quality is unresolved",async()=>{
  const f=fixture([], [hit("subd","body",{kind:"face",id:"f3"})]),old=deferredQuality(),fresh=deferredQuality();
  const quality=vi.fn((_v:KernelReadProjectionV2,_cmd:unknown,_signal?:AbortSignal)=>fresh.promise)
    .mockReturnValueOnce(old.promise);
  const tool=createExactSubdToolV2(f.ports,()=>f.view,quality);
  tool.start("ExtractSrf","_SubD","mm",chart);
  await tick();
  f.session().exactCurveConstruction!.text("Tolerance=0.25mm");
  await tick();
  expect(f.peek).toHaveBeenCalledTimes(2);
  expect(f.peek.mock.lastCall?.[1].op).toMatchObject({op:"extract",tolerance:.00025});
  expect(quality).toHaveBeenCalledTimes(2);
  expect(quality.mock.calls[0]?.[2]?.aborted).toBe(true);
  expect(quality.mock.calls[1]?.[2]?.aborted).toBe(false);
  const next=f.peek.mock.lastCall?.[1];
  old.resolve([oneSharpFace]);await tick();
  expect(f.ports.report).not.toHaveBeenCalledWith("info",expect.stringContaining("ExtractSrf quality:"));
  fresh.reject(Error("current quality transport"));await tick();
  expect(f.ports.report).toHaveBeenLastCalledWith("info","ExtractSrf quality: Native conversion quality unavailable for this preview.");
  await tool.finish();
  expect(f.execute.mock.calls).toEqual([[f.lease,next]]);
});

it("still serializes geometry previews when a cancelled draft's actual peek is in flight",async()=>{
  const f=fixture([], [hit("subd","body",{kind:"face",id:"f3"})]),old={lease:f.lease,bodies:[],curves:[],points:[]};
  let finishPeek!:(value:typeof old)=>void;
  f.peek.mockImplementationOnce(()=>new Promise(resolve=>{finishPeek=resolve;}));
  const quality=vi.fn(async()=>[oneSharpFace]),tool=createExactSubdToolV2(f.ports,()=>f.view,quality);
  tool.start("ExtractSrf","_SubD","m",chart);await tick();
  f.session().exactDocumentCancel?.();
  tool.start("SubDPlane","Width=3 Depth=2","m",chart);
  f.session().exactCurveConstruction!.point([2,3,4]);await tick();
  expect(f.peek).toHaveBeenCalledOnce();
  finishPeek(old);await tick();
  expect(f.peek).toHaveBeenCalledTimes(2);
  expect(f.paint.mock.calls.some(([value])=>value===old)).toBe(false);
  expect(quality).not.toHaveBeenCalled();
  await tool.finish();
  expect(f.execute.mock.calls).toEqual([[f.lease,f.peek.mock.lastCall?.[1]]]);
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
