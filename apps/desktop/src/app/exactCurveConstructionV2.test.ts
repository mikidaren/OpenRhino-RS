import type {ExactCurveExtrudePreviewV2} from "./exactCurveExtrudePreviewV2";
import {describe,expect,it,vi} from "vitest";
import {createExactCurveConstructionV2,type ExactCurveConstructionRequestV2} from "./exactCurveConstructionV2";
import {matchesSurfacePreparationV2} from "../api/kernelPreparedSurfaceV2";
import {captureExactLayerCreationV2,layerCreationDisplayKindV2,layerCreationIdentityV2} from "./exactLayerCreationV2";
import type {PreparedSurfaceV2} from "./exactSurfacePickToolV2";
import type {KernelCurveRenderCacheV2,KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";

const vec=(x:number,y:number,z:number)=>({x,y,z});
const frame={origin:vec(0,0,0),x_axis:vec(1,0,0),y_axis:vec(0,1,0),normal:vec(0,0,1)};
const pick={kind:"curve",entityId:"source",documentId:"doc",revision:1} as ExactCurvePickV2;
const flush=async()=>{await Promise.resolve();await Promise.resolve();await Promise.resolve();};
const immediateReview=()=>({confirm:vi.fn<ExactCurveExtrudePreviewV2["confirm"]>(async()=>({kind:"published"})),show:vi.fn(),retire:vi.fn(async()=>{}),cancel:vi.fn(),invalidate:vi.fn()});
function fixture(preselected=false,delay?:Promise<PreparedSurfaceV2>,review?:ReturnType<typeof immediateReview>,representation:KernelCurveRenderCacheV2["representation"]="line"){
  let mode:InteractiveSessionState|null=null,revision=1;
  const execute=vi.fn(async(_lease?:unknown,_command?:unknown)=>({kind:"published"}));
  const extrudePreview=review??immediateReview();
  if(!review)extrudePreview.confirm.mockImplementation(r=>execute(r.lease,r.command));
  const prepare=vi.fn(async (_lease:unknown,req:ExactCurveConstructionRequestV2)=>delay??({
    kind:"prepared",command:{type:req.type==="extrude_curve"?"sweep1":"line",id:req.bodyId},
  } as const));
  const report=vi.fn();
  const tool=createExactCurveConstructionV2({
    current:()=>({documentId:"doc",revision}),selected:()=>preselected?pick:undefined,
    resolve:p=>p===pick?{entityId:"source",representation,placement:frame,positions:[[3,5,0],[7,5,0]]}:undefined,
    session:()=>mode,setSession:next=>{mode=next;},prepare,execute,extrudePreview,
    mintId:()=>"output",report,
  });
  return {tool,mode:()=>mode,prepare,execute,extrudePreview,report,change:()=>{revision+=1;}};
}
describe("live exact curve construction",()=>{
  it.each(["Solid=Yes","Solid=No"])("presents two signed one-sided native heights for %s before one confirmed write",async(option)=>{
    const review=immediateReview(),f=fixture(true,undefined,review);
    f.tool.start("ExtrudeCrv",option,"m",frame);
    for(const [index,height] of [0.26,-0.53].entries()){
      f.mode()!.exactCurveConstruction!.hover!([3,5,height]);
      await vi.waitFor(()=>expect(review.show).toHaveBeenCalledTimes(index+1));
      const request=f.prepare.mock.lastCall?.[1];
      expect(request).toMatchObject({type:"extrude_curve",distance:height,solid:option==="Solid=Yes"});
      expect(request).not.toHaveProperty("bothSides");
    }
    expect(review.confirm).not.toHaveBeenCalled();
    let retired!:()=>void;
    review.retire.mockImplementationOnce(()=>new Promise(resolve=>{retired=resolve;}));
    f.mode()!.exactCurveConstruction!.text("-450mm");
    await vi.waitFor(()=>expect(review.retire).toHaveBeenCalledTimes(3));
    expect(f.prepare).toHaveBeenCalledTimes(2);
    retired();
    await vi.waitFor(()=>expect(review.confirm).toHaveBeenCalledOnce());
    expect(f.prepare.mock.lastCall?.[1]).toMatchObject({distance:-0.45});
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("presents an exact symmetric uncapped candidate while hovering and passes the prepared typed command to frame confirmation",async()=>{
    const review=immediateReview(),f=fixture(true,undefined,review);
    f.tool.start("ExtrudeCrv","Solid=No","m",frame);
    f.mode()?.exactCurveConstruction?.text("BothSides=Yes");
    review.cancel.mockClear();
    f.mode()?.exactCurveConstruction?.hover?.([3,5,-0.4]);
    await vi.waitFor(()=>expect(review.show).toHaveBeenCalledTimes(1));
    expect(f.prepare).toHaveBeenLastCalledWith(expect.anything(),expect.objectContaining({solid:false,bothSides:true,distance:-0.4}));
    expect(review.show).toHaveBeenCalledWith(expect.objectContaining({id:"output",command:{type:"sweep1",id:"output"}}));
    expect(review.confirm).not.toHaveBeenCalled();
    let released!:()=>void;
    review.retire.mockImplementationOnce(()=>new Promise(resolve=>{released=resolve;}));
    f.mode()?.exactCurveConstruction?.hover?.([3,5,-0.6]);
    await vi.waitFor(()=>expect(review.retire).toHaveBeenCalledTimes(2));
    expect(f.prepare).toHaveBeenCalledTimes(1);
    f.mode()?.exactCurveConstruction?.hover?.([3,5,-0.74]);
    released();
    await vi.waitFor(()=>expect(review.show).toHaveBeenCalledTimes(2));
    expect(f.prepare).toHaveBeenCalledTimes(2);
    expect(f.prepare).toHaveBeenLastCalledWith(expect.anything(),expect.objectContaining({distance:-0.74}));
    f.mode()?.exactCurveConstruction?.text("-450mm");
    await vi.waitFor(()=>expect(review.confirm).toHaveBeenCalledTimes(1));
    expect(review.confirm).toHaveBeenCalledWith(expect.objectContaining({id:"output",command:{type:"sweep1",id:"output"}}));
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("Escape during symmetric hover retirement prevents any stale follow-up prepare",async()=>{
    const review=immediateReview(),f=fixture(true,undefined,review);
    f.tool.start("ExtrudeCrv","Solid=No","m",frame);
    f.mode()?.exactCurveConstruction?.text("BothSides=Yes");
    let released!:()=>void;
    review.retire.mockImplementationOnce(()=>new Promise(resolve=>{released=resolve;}));
    f.mode()?.exactCurveConstruction?.hover?.([3,5,0.4]);
    await vi.waitFor(()=>expect(review.retire).toHaveBeenCalledOnce());
    f.tool.cancel();
    expect(f.mode()).toBeNull();
    released();await flush();
    expect(f.prepare).not.toHaveBeenCalled();
    expect(review.show).not.toHaveBeenCalled();
    expect(review.confirm).not.toHaveBeenCalled();
  });
  it("holds the same prepared exact command until its native preview frame resolves",async()=>{
    let painted!:(ok:boolean)=>void;
    const review=immediateReview();
    review.confirm.mockImplementation(async()=>await new Promise<boolean>(resolve=>{painted=resolve;})?{kind:"published"}:{kind:"rejected"});
    const f=fixture(true,undefined,review);
    f.tool.start("ExtrudeCrv","Solid=No","m",frame);
    f.mode()?.exactCurveConstruction?.text("-450mm");await flush();
    expect(review.confirm).toHaveBeenCalledWith(expect.objectContaining({id:"output",command:{type:"sweep1",id:"output"}}));
    expect(f.execute).not.toHaveBeenCalled();
    painted(true);await flush();
    expect(review.confirm).toHaveBeenCalledTimes(1);
    expect(f.execute).not.toHaveBeenCalled(); // the preview owner commits, never a second execute
    expect(f.mode()).toBeNull();
  });
  it("retires the pending exact height on Escape without accepting a later draw",async()=>{
    let painted!:(ok:boolean)=>void;
    const review=immediateReview();
    review.confirm.mockImplementation(async()=>await new Promise<boolean>(resolve=>{painted=resolve;})?{kind:"published"}:{kind:"rejected"});
    const f=fixture(true,undefined,review);
    f.tool.start("ExtrudeCrv","","m",frame);
    f.mode()?.exactCurveConstruction?.text("-450mm");await flush();
    f.tool.cancel();expect(review.cancel).toHaveBeenCalledOnce();
    painted(true);await flush();
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("waits for post-selection confirmation, shows signed-height ghost, then commits one typed extrusion",async()=>{
    const f=fixture();
    f.tool.start("ExtrudeCrv","","m",frame);
    expect(f.mode()).toBeNull();
    expect(f.tool.pick(pick)).toBe(true);
    expect(f.mode()).toBeNull();
    expect(f.tool.finish()).toBe(true);
    const capture=f.mode()?.exactCurveConstruction;
    expect(capture?.preview([3,5,-2])?.guideLines).toContainEqual({from:[3,5,-2],to:[7,5,-2]});
    expect(f.prepare).not.toHaveBeenCalled();
    capture?.text("-3m");
    await flush();
    expect(f.prepare).toHaveBeenCalledWith({documentId:"doc",revision:1},
      {type:"extrude_curve",sourcePlane:true,frame,profile:"source",bodyId:"output",distance:-3,solid:undefined});
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.prepare).toHaveBeenCalledTimes(1);
    expect(f.mode()).toBeNull();
  });
  it("pins the reviewed left solid variant to Solid=Yes through pick, confirmation, and typed height",async()=>{
    const f=fixture();
    f.tool.start("ExtrudeCrv","","m",frame,true);
    expect(f.mode()).toBeNull();
    f.tool.pick(pick);f.tool.finish();
    let capture=f.mode()!.exactCurveConstruction!;
    capture.text("Solid=No");
    expect(f.mode()?.options.Solid).toBe("Yes");
    capture=f.mode()!.exactCurveConstruction!;
    expect(capture.preview([3,5,2])?.guideLines).toContainEqual({from:[3,5,2],to:[7,5,2]});
    expect(f.prepare).not.toHaveBeenCalled();
    capture.text("2m");
    await flush();
    expect(f.prepare).toHaveBeenCalledWith({documentId:"doc",revision:1},
      {type:"extrude_curve",sourcePlane:true,frame,profile:"source",bodyId:"output",distance:2,solid:true});
    expect(f.execute).toHaveBeenCalledTimes(1);
  });

  it.each(["typed","mouse"] as const)("routes a live circle %s through the signed-height native preview owner only",async(input)=>{
    let mode:InteractiveSessionState|null=null;const getMode=():InteractiveSessionState|null=>mode;
    const hover=vi.fn((_r:unknown)=>{}),confirm=vi.fn(async(_r:unknown)=>true),cancel=vi.fn(),execute=vi.fn(),prepare=vi.fn();
    const cache={entityId:pick.entityId,representation:"conic_polyline" as const,placement:frame,positions:[[2,0,0],[0,2,0],[-2,0,0],[2,0,0]] as const};
    const t=createExactCurveConstructionV2({current:()=>pick,resolve:p=>p===pick?cache:undefined,selected:()=>undefined,
      session:getMode,setSession:v=>{mode=v;},prepare,execute,mintId:()=>"new",report:()=>{},extrudePreview:immediateReview(),circleHeight:{hover,confirm,cancel,invalidate:()=>{}}});
    t.start("ExtrudeCrv","","m",frame);t.pick(pick);expect(getMode()).toBeNull();t.finish();
    getMode()!.exactCurveConstruction!.text("BothSides=Yes");const cap=getMode()!.exactCurveConstruction!;
    cap.hover!([2,0,3]);expect(hover.mock.lastCall?.[0]).toMatchObject({pick,frame,distance:3});
    if(input==="mouse")cap.point([2,0,-2]);else cap.text("-2m");
    await flush();expect(confirm).toHaveBeenCalledOnce();expect(confirm).toHaveBeenCalledWith(expect.objectContaining({pick,frame,distance:-2}));
    expect(execute).not.toHaveBeenCalled();expect(prepare).not.toHaveBeenCalled();expect(getMode()).toBeNull();
  });
  it("routes command-bar Escape to exactly the owner of a circular height hover",()=>{
    let mode:InteractiveSessionState|null=null;const get=():InteractiveSessionState|null=>mode;
    const cancel=vi.fn(),hover=vi.fn(),confirm=vi.fn(),execute=vi.fn(),prepare=vi.fn();
    const cache={entityId:pick.entityId,representation:"conic_polyline" as const,placement:frame,positions:[[2,0,0],[0,2,0],[-2,0,0]] as const};
    const t=createExactCurveConstructionV2({current:()=>pick,resolve:p=>p===pick?cache:undefined,selected:()=>pick,
      session:get,setSession:v=>{mode=v;},prepare,execute,mintId:()=>"new",report:()=>{},extrudePreview:immediateReview(),circleHeight:{hover,confirm,cancel,invalidate:()=>{}}});
    t.start("ExtrudeCrv","BothSides=Yes","m",frame);const old=get()!;
    old.exactCurveConstruction!.hover!([2,0,3]);expect(hover).toHaveBeenCalledOnce();
    old.exactCurveConstruction!.hoverInvalid?.();expect(cancel).not.toHaveBeenCalled();
    old.exactDocumentCancel!();expect(cancel).toHaveBeenCalledOnce();expect(get()).toBeNull();
    old.exactDocumentCancel!();expect(cancel).toHaveBeenCalledOnce();expect(execute).not.toHaveBeenCalled();
  });
  const edgeArchive=(id:string,d:number,kind="line",bottom=-d)=>({kind:"prepared",command:{
    type:"import_brep",archive:JSON.stringify({schema:"tomo.brep/2",id,placement:frame,
      edges:[{curve:{kind,start:vec(1,2,bottom),end:vec(1,2,d)}}]})
  }} as const);
  it("shows two native centered solid candidates and retires the active one before a single confirmation",async()=>{
    const f=fixture(),result=edgeArchive("output",3);
    f.prepare.mockResolvedValue(result);
    f.tool.start("ExtrudeCrv","","m",frame);
    f.tool.pick(pick);expect(f.mode()).toBeNull();f.tool.finish();
    f.mode()!.exactCurveConstruction!.text("BothSides=Yes");
    expect(f.mode()!.options.BothSides).toBe("Yes");
    expect(f.prepare).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
    for(const [index,height] of [3,-4].entries()){
      f.mode()!.exactCurveConstruction!.hover!([3,5,height]);
      await vi.waitFor(()=>expect(f.extrudePreview.show).toHaveBeenCalledTimes(index+1));
      expect(f.prepare).toHaveBeenLastCalledWith({documentId:"doc",revision:1},
        {type:"extrude_curve",sourcePlane:true,frame,profile:"source",bodyId:"output",distance:height,solid:undefined,bothSides:true});
      expect(f.extrudePreview.show).toHaveBeenLastCalledWith(expect.objectContaining({id:"output",command:result.command}));
      expect(f.mode()!.exactCurveConstruction!.preview([3,5,height])?.guideLines).toEqual([]);
    }
    expect(f.execute).not.toHaveBeenCalled();
    f.mode()!.exactCurveConstruction!.text("3m");
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledOnce());
    expect(f.extrudePreview.retire).toHaveBeenCalledTimes(3);
    expect(f.execute).toHaveBeenCalledWith({documentId:"doc",revision:1},result.command);
  });
  it("does not paint or commit an obsolete two-sided request after cancellation",async()=>{
    let release!:(r:PreparedSurfaceV2)=>void;
    const f=fixture(true,new Promise(r=>{release=r;}));
    f.tool.start("ExtrudeCrv","BothSides=Yes","m",frame);
    const cap=f.mode()!.exactCurveConstruction!;cap.hover!([3,5,4]);
    await vi.waitFor(()=>expect(f.prepare).toHaveBeenCalledOnce());cap.point([3,5,4]);
    f.tool.cancel();f.change();release(edgeArchive("output",4));await flush();await flush();
    expect(f.mode()).toBeNull();expect(f.execute).not.toHaveBeenCalled();expect(f.prepare).toHaveBeenCalledOnce();
  });
  it("coalesces hover reads; a late reply never paints the wrong distance or writes",async()=>{
    const f=fixture(true);
    const q:Array<(r:PreparedSurfaceV2)=>void>=[];
    f.prepare.mockImplementation(()=>new Promise(resolve=>q.push(resolve)));
    f.tool.start("ExtrudeCrv","BothSides=Yes","m",frame);
    const cap=f.mode()!.exactCurveConstruction!;
    cap.hover!([3,5,1]);
    await vi.waitFor(()=>expect(f.prepare).toHaveBeenCalledOnce());
    for(const d of [2,3,4])cap.hover!([3,5,d]);
    q.shift()!(edgeArchive("output",1));
    await vi.waitFor(()=>expect(f.prepare).toHaveBeenCalledTimes(2));
    expect(f.prepare.mock.lastCall?.[1]).toMatchObject({distance:4,bothSides:true});
    expect(cap.preview([3,5,1])).toBeNull();expect(cap.preview([3,5,4])).toBeNull();
    q.shift()!(edgeArchive("output",4));
    await vi.waitFor(()=>expect(f.extrudePreview.show).toHaveBeenCalledTimes(1));
    expect(f.extrudePreview.show).toHaveBeenLastCalledWith(expect.objectContaining({command:edgeArchive("output",4).command}));
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("discards a preparation if the document revision advances before the commit",async()=>{
    let release!:(r:PreparedSurfaceV2)=>void;
    const f=fixture(true,new Promise(r=>{release=r;}));
    f.tool.start("ExtrudeCrv","BothSides=Yes","m",frame);
    f.mode()!.exactCurveConstruction!.text("4m");
    await vi.waitFor(()=>expect(f.prepare).toHaveBeenCalledOnce());f.change();
    release(edgeArchive("output",4));await flush();await flush();expect(f.execute).not.toHaveBeenCalled();
  });
  it("does not invent geometry on rejection or impose a line-only check on a genuine native result",async()=>{
    const f=fixture(true);
    f.prepare.mockResolvedValueOnce({kind:"rejected",code:"unsupported"});
    f.tool.start("ExtrudeCrv","BothSides=Yes","m",frame);
    f.mode()!.exactCurveConstruction!.text("2");
    await vi.waitFor(()=>expect(f.prepare).toHaveBeenCalledOnce());
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.extrudePreview.confirm).not.toHaveBeenCalled();
    const arc=edgeArchive("output",2,"arc");
    f.prepare.mockResolvedValue(arc);
    f.mode()!.exactCurveConstruction!.text("2");
    await vi.waitFor(()=>expect(f.extrudePreview.confirm).toHaveBeenCalledOnce());
    expect(f.extrudePreview.confirm).toHaveBeenCalledWith(expect.objectContaining({command:arc.command}));
  });
  const paired={type:"extrude_profile_options",id:"output",both_sides:true,distance:-2};
  it.each([
    {name:"loose one-sided Sweep1",authored:false,command:{type:"sweep1",id:"output"}},
    {name:"loose archive for another body",authored:false,command:edgeArchive("other",2).command},
    {name:"authored ordinary sweep",authored:true,command:{type:"sweep1",id:"output"}},
    {name:"authored one-sided extrusion",authored:true,command:{type:"extrude_profile",id:"output"}},
    {name:"authored options not paired",authored:true,command:{...paired,both_sides:false}},
    {name:"authored options with stale signed height",authored:true,command:{...paired,distance:2}},
    {name:"authored options for another body",authored:true,command:{...paired,id:"other"}},
  ])("never paints or commits $name for a capped paired request",async({authored,command})=>{
    const f=fixture(true);
    const creation={kind:"ready" as const,authored:true,current:()=>true,wrap:vi.fn()};
    f.prepare.mockResolvedValue({kind:"prepared",command});
    f.tool.start("ExtrudeCrv","BothSides=Yes","m",frame,undefined,authored?creation:undefined);
    const capture=f.mode()!.exactCurveConstruction!;
    const cancelled=f.extrudePreview.cancel.mock.calls.length;
    capture.hover!([3,5,-2]);
    await vi.waitFor(()=>expect(f.extrudePreview.cancel).toHaveBeenCalledTimes(cancelled+1));
    capture.text("-2m");
    await vi.waitFor(()=>expect(f.report).toHaveBeenCalledWith("error",expect.stringContaining("invalidSurfacePreparation")));
    expect(f.prepare).toHaveBeenCalledTimes(2);
    expect(f.extrudePreview.show).not.toHaveBeenCalled();expect(f.extrudePreview.confirm).not.toHaveBeenCalled();
    expect(creation.wrap).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  });
  const centered={type:"extrude_centered_curve",id:"output",source:"source",direction:frame.normal,distance:-2};
  it.each([false,true])("keeps paired rational source and signed request for the exact preview (authored=%s)",async(authored)=>{
    const f=fixture(true,undefined,undefined,"nurbs_polyline");
    const lease={documentId:"doc",revision:1};
    const layer="00000000-0000-0000-0000-000000000105",objectId="00000000-0000-0000-0000-000000000106";
    const view:KernelReadProjectionV2={...lease,caches:[],curveCaches:[],unavailable:[],undoDepth:1,redoDepth:0,
      documentGraph:{status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],objects:[],instances:[],groups:[],
        materials:[],definitions:[],definitionViews:[],layers:[{id:layer,name:"Ellipse Study",parent:null,material:null,
          visible:true,locked:false,expanded:true,color:[135,185,210,0],plot_color:[0,0,0,0],plot_weight_mm:0}]}};
    const state={session:{},owner:{},lease,view,workspaceRevision:10,layerName:"Ellipse Study",layerVersion:0,selectionVersion:1,defaultWritable:false};
    const creation=captureExactLayerCreationV2(()=>state,()=>objectId);
    if(creation.kind!=="ready")throw Error(creation.reason);
    const command=(distance:number)=>{
      const geometry={...centered,distance};
      return authored?{type:"document_edit",edit:{kind:"create_on_layer",edit:{layer,object_id:objectId,geometry}}}:geometry;
    };
    f.prepare.mockImplementation(async(_lease,request)=>({kind:"prepared",command:{...centered,distance:"distance" in request?request.distance:-2}}));
    f.tool.start("ExtrudeCrv","BothSides=Yes","m",frame,undefined,authored?creation:undefined);
    f.mode()!.exactCurveConstruction!.text("Solid=Yes");
    const capture=f.mode()!.exactCurveConstruction!;
    for(const [index,distance] of [1.5,-2].entries()){
      capture.hover!([3,5,distance]);
      await vi.waitFor(()=>expect(f.extrudePreview.show).toHaveBeenCalledTimes(index+1));
      expect(f.extrudePreview.show).toHaveBeenLastCalledWith(expect.objectContaining({lease,id:"output",command:command(distance)}));
    }
    if(authored){
      const identity=layerCreationIdentityV2(command(-2))!;
      expect(identity).toEqual({layer,objectId,entityId:"output",kind:"extrude_centered_curve"});
      expect(layerCreationDisplayKindV2(identity.kind)).toBe("body");
      expect(creation.wrap({type:"import_brep",archive:"{}"},lease).kind).toBe("rejected");
    }
    expect(f.execute).not.toHaveBeenCalled();
    capture.text("-2m");
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledOnce());
    expect(f.execute).toHaveBeenCalledWith(lease,command(-2));
  });
  it.each([
    {command:{...centered,id:"other"},bothSides:true,solid:true},
    {command:{...centered,source:"other"},bothSides:true,solid:true},
    {command:{...centered,direction:vec(0,1,0)},bothSides:true,solid:true},
    {command:{...centered,distance:2},bothSides:true,solid:true},
    {command:centered,bothSides:true,solid:false},
    {command:centered,bothSides:false,solid:true},
  ])("does not stage an unrelated or mismatched centered command",async({command,bothSides,solid})=>{
    const f=fixture(true);
    f.prepare.mockResolvedValue({kind:"prepared",command});
    f.tool.start("ExtrudeCrv",`BothSides=${bothSides?"Yes":"No"}`,"m",frame);
    f.mode()!.exactCurveConstruction!.text(`Solid=${solid?"Yes":"No"}`);
    f.mode()!.exactCurveConstruction!.text("-2m");
    await vi.waitFor(()=>expect(f.report).toHaveBeenCalledWith("error",expect.stringContaining("invalidSurfacePreparation")));
    expect(f.extrudePreview.confirm).not.toHaveBeenCalled();
    expect(f.execute).not.toHaveBeenCalled();
  });
  it.each([true,false])("accepts the proper authored paired descriptor (solid=%s)",async(solid)=>{
    const f=fixture(true);
    const command=solid?paired:{type:"sweep1",id:"output"};
    const wrapped={type:"document_edit",edit:{kind:"create_on_layer",edit:{geometry:command}}};
    const creation={kind:"ready" as const,authored:true,current:()=>true,
      wrap:vi.fn(()=>({kind:"ready" as const,command:wrapped}))};
    f.prepare.mockResolvedValue({kind:"prepared",command});
    f.tool.start("ExtrudeCrv","BothSides=Yes","m",frame,undefined,creation);
    if(!solid)f.mode()!.exactCurveConstruction!.text("Solid=No");
    const capture=f.mode()!.exactCurveConstruction!;
    capture.hover!([3,5,-2]);
    await vi.waitFor(()=>expect(f.extrudePreview.show).toHaveBeenCalledWith(expect.objectContaining({command:wrapped})));
    capture.text("-2m");
    await vi.waitFor(()=>expect(f.execute).toHaveBeenCalledOnce());
    expect(f.execute).toHaveBeenCalledWith({documentId:"doc",revision:1},wrapped);
  });
  it("waits for distance and side, shows distinct ghosts, forwards the actual through-point to Rust",async()=>{
    const f=fixture(true);
    f.tool.start("Offset","","m",frame);
    f.mode()?.exactCurveConstruction?.point([4,9,0]);
    expect(f.prepare).not.toHaveBeenCalled();
    f.mode()?.exactCurveConstruction?.text("Distance=2m");
    const capture=f.mode()!.exactCurveConstruction!;
    expect(capture.preview([4,9,0])?.guideLines[0]?.from).toEqual([3,7,0]);
    expect(capture.preview([4,1,0])?.guideLines[0]?.from).toEqual([3,3,0]);
    expect(f.prepare).not.toHaveBeenCalled();
    capture.text("ThroughPoint");
    f.mode()?.exactCurveConstruction?.point([4,1.25,0]);
    await flush();
    expect(f.prepare).toHaveBeenCalledWith({documentId:"doc",revision:1},
      {type:"offset_curve",frame,profile:"source",bodyId:"output",distance:undefined,sidePoint:vec(4,1.25,0)});
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.prepare).toHaveBeenCalledTimes(1);
  });
  it("never publishes a legacy edit or a late preparation after Escape/revision change",async()=>{
    let release!:(reply:PreparedSurfaceV2)=>void;
    const f=fixture(true,new Promise(resolve=>{release=resolve;}));
    f.tool.start("Offset","Distance=2m","m",frame);
    f.mode()?.exactCurveConstruction?.point([4,9,0]);
    f.tool.cancel();
    f.change();
    release({kind:"prepared",command:{type:"line",id:"output"}});
    await flush();
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.mode()).toBeNull();
  });
  it("rejects wrong command kinds and output IDs including the serialized capped body",()=>{
    const request={type:"extrude_curve",sourcePlane:true,frame,profile:"source",bodyId:"output",distance:2} as const;
    const archive=(id:string)=>JSON.stringify({schema:"tomo.brep/2",id});
    expect(matchesSurfacePreparationV2(request,{type:"import_brep",archive:archive("output")})).toBe(true);
    expect(matchesSurfacePreparationV2(request,{type:"import_brep",archive:archive("source")})).toBe(false);
    expect(matchesSurfacePreparationV2(request,{type:"remove",id:"output"})).toBe(false);
    const offset={...request,type:"offset_curve",sidePoint:vec(4,9,0)} as const;
    expect(matchesSurfacePreparationV2(offset,{type:"line",id:"output"})).toBe(true);
    expect(matchesSurfacePreparationV2(offset,{type:"offset2d",id:"output"})).toBe(false);
  });
});

it("authorizes the Rust-derived extrusion descriptor on its captured native layer, not an arbitrary imported archive",async()=>{
  const f=fixture(),wrapped={type:"document_edit",edit:{kind:"create_on_layer",edit:{geometry:{type:"sweep1",id:"output"}}}};
  const creation={kind:"ready" as const,authored:true,current:()=>true,wrap:vi.fn(()=>({kind:"ready" as const,command:wrapped}))};
  f.tool.start("ExtrudeCrv","","m",frame,undefined,creation);
  f.tool.pick(pick);f.tool.finish();f.mode()!.exactCurveConstruction!.text("2m");await flush();
  const request={type:"extrude_curve",sourcePlane:true,frame,profile:"source",bodyId:"output",distance:2,solid:undefined,authored:true};
  expect(f.prepare).toHaveBeenCalledWith({documentId:"doc",revision:1},request);
  expect(creation.wrap).toHaveBeenCalledWith({type:"sweep1",id:"output"},{documentId:"doc",revision:1});
  expect(f.execute).toHaveBeenCalledOnce();expect(f.execute).toHaveBeenCalledWith({documentId:"doc",revision:1},wrapped);
  expect(matchesSurfacePreparationV2(request,{type:"sweep1",id:"output"})).toBe(true);
  expect(matchesSurfacePreparationV2(request,{type:"extrude_profile_options",id:"output"})).toBe(true);
  expect(matchesSurfacePreparationV2(request,{type:"import_brep",archive:JSON.stringify({schema:"tomo.brep/2",id:"output"})})).toBe(false);
});
