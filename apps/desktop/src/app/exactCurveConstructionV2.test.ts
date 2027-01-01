import type {ExactCurveExtrudePreviewV2} from "./exactCurveExtrudePreviewV2";
import {describe,expect,it,vi} from "vitest";
import {createExactCurveConstructionV2,type ExactCurveConstructionRequestV2} from "./exactCurveConstructionV2";
import {matchesSurfacePreparationV2} from "../api/kernelPreparedSurfaceV2";
import type {PreparedSurfaceV2} from "./exactSurfacePickToolV2";
import type {InteractiveSessionState} from "../types/blueprint";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";

const vec=(x:number,y:number,z:number)=>({x,y,z});
const frame={origin:vec(0,0,0),x_axis:vec(1,0,0),y_axis:vec(0,1,0),normal:vec(0,0,1)};
const pick={kind:"curve",entityId:"source",documentId:"doc",revision:1} as ExactCurvePickV2;
const flush=async()=>{await Promise.resolve();await Promise.resolve();await Promise.resolve();};
const immediateReview=()=>({confirm:vi.fn<ExactCurveExtrudePreviewV2["confirm"]>(async()=>({kind:"published"})),show:vi.fn(),retire:vi.fn(async()=>{}),cancel:vi.fn(),invalidate:vi.fn()});
function fixture(preselected=false,delay?:Promise<PreparedSurfaceV2>,review?:ReturnType<typeof immediateReview>){
  let mode:InteractiveSessionState|null=null,revision=1;
  const execute=vi.fn(async(_lease?:unknown,_command?:unknown)=>({kind:"published"}));
  const extrudePreview=review??immediateReview();
  if(!review)extrudePreview.confirm.mockImplementation(r=>execute(r.lease,r.command));
  const prepare=vi.fn(async (_lease:unknown,req:ExactCurveConstructionRequestV2)=>delay??({
    kind:"prepared",command:{type:req.type==="extrude_curve"?"sweep1":"line",id:req.bodyId},
  } as const));
  const tool=createExactCurveConstructionV2({
    current:()=>({documentId:"doc",revision}),selected:()=>preselected?pick:undefined,
    resolve:p=>p===pick?{entityId:"source",representation:"line",placement:frame,positions:[[3,5,0],[7,5,0]]}:undefined,
    session:()=>mode,setSession:next=>{mode=next;},prepare,execute,extrudePreview,
    mintId:()=>"output",report:()=>{},
  });
  return {tool,mode:()=>mode,prepare,execute,extrudePreview,change:()=>{revision+=1;}};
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
    old.exactDocumentCancel!();expect(cancel).toHaveBeenCalledOnce();expect(get()).toBeNull();
    old.exactDocumentCancel!();expect(cancel).toHaveBeenCalledOnce();expect(execute).not.toHaveBeenCalled();
  });
  const edgeArchive=(id:string,d:number,kind="line",bottom=-d)=>({kind:"prepared",command:{
    type:"import_brep",archive:JSON.stringify({schema:"tomo.brep/2",id,placement:frame,
      edges:[{curve:{kind,start:vec(1,2,bottom),end:vec(1,2,d)}}]})
  }} as const);
  it("sends BothSides only after the selected profile is confirmed and draws only returned edges",async()=>{
    const f=fixture(), result=edgeArchive("output",3);
    f.prepare.mockResolvedValue(result);
    f.tool.start("ExtrudeCrv","","m",frame);
    f.tool.pick(pick);expect(f.mode()).toBeNull();f.tool.finish();
    f.mode()!.exactCurveConstruction!.text("BothSides=Yes");
    expect(f.mode()!.options.BothSides).toBe("Yes");
    expect(f.prepare).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
    let cap=f.mode()!.exactCurveConstruction!;
    expect(cap.preview([3,5,3])).toBeNull();
    cap.hover!([3,5,3]);await vi.waitFor(()=>expect(f.mode()!.exactCurveConstruction!.preview([3,5,3])?.guideLines)
      .toEqual([{from:[1,2,-3],to:[1,2,3]}]));
    expect(f.mode()!.exactCurveConstruction!.preview([3,5,4])).toBeNull();
    expect(f.prepare).toHaveBeenCalledWith({documentId:"doc",revision:1},
      {type:"extrude_curve",sourcePlane:true,frame,profile:"source",bodyId:"output",distance:3,solid:undefined,bothSides:true});
    expect(f.execute).not.toHaveBeenCalled();
    cap=f.mode()!.exactCurveConstruction!;cap.text("3m");await flush();
    expect(f.execute).toHaveBeenCalledOnce();expect(f.execute).toHaveBeenCalledWith({documentId:"doc",revision:1},result.command);
  });
  it("does not paint or commit an obsolete two-sided request after cancellation",async()=>{
    let release!:(r:PreparedSurfaceV2)=>void;
    const f=fixture(true,new Promise(r=>{release=r;}));
    f.tool.start("ExtrudeCrv","BothSides=Yes","m",frame);
    const cap=f.mode()!.exactCurveConstruction!;cap.hover!([3,5,4]);cap.point([3,5,4]);
    f.tool.cancel();f.change();release(edgeArchive("output",4));await flush();await flush();
    expect(f.mode()).toBeNull();expect(f.execute).not.toHaveBeenCalled();expect(f.prepare).toHaveBeenCalledOnce();
  });
  it("coalesces hover reads; a late reply never paints the wrong distance or writes",async()=>{
    const f=fixture(true);
    const q:Array<(r:PreparedSurfaceV2)=>void>=[];
    f.prepare.mockImplementation(()=>new Promise(resolve=>q.push(resolve)));
    f.tool.start("ExtrudeCrv","BothSides=Yes","m",frame);
    const cap=f.mode()!.exactCurveConstruction!;
    for(const d of [1,2,3,4])cap.hover!([3,5,d]);
    expect(f.prepare).toHaveBeenCalledOnce();q.shift()!(edgeArchive("output",1));
    await vi.waitFor(()=>expect(f.prepare).toHaveBeenCalledTimes(2));
    expect(f.prepare.mock.lastCall?.[1]).toMatchObject({distance:4,bothSides:true});
    expect(cap.preview([3,5,1])).toBeNull();expect(cap.preview([3,5,4])).toBeNull();
    q.shift()!(edgeArchive("output",4));
    await vi.waitFor(()=>expect(cap.preview([3,5,4])?.guideLines[0]).toEqual({from:[1,2,-4],to:[1,2,4]}));
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("discards a preparation if the document revision advances before the commit",async()=>{
    let release!:(r:PreparedSurfaceV2)=>void;
    const f=fixture(true,new Promise(r=>{release=r;}));
    f.tool.start("ExtrudeCrv","BothSides=Yes","m",frame);
    f.mode()!.exactCurveConstruction!.text("4m");f.change();
    release(edgeArchive("output",4));await flush();await flush();expect(f.execute).not.toHaveBeenCalled();
  });
  it("never substitutes a one-sided sweep or an incompatible returned archive for BothSides",async()=>{
    for(const reply of [{kind:"prepared",command:{type:"sweep1",id:"output"}} as const,
      edgeArchive("other",2),edgeArchive("output",2,"arc"),edgeArchive("output",2,"line",0),edgeArchive("output",1),{kind:"rejected",code:"unsupported"} as const]){
      const f=fixture(true);f.prepare.mockResolvedValue(reply);
      f.tool.start("ExtrudeCrv","BothSides=Yes","m",frame);
      f.mode()!.exactCurveConstruction!.text("2");await flush();expect(f.execute).not.toHaveBeenCalled();
      expect(f.mode()?.options.BothSides).toBe("Yes");
      f.mode()!.exactCurveConstruction!.text("BothSides=No");
      expect(f.mode()?.options.BothSides).toBe("No");
    }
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
