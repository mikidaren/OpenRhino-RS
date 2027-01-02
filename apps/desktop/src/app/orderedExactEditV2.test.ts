import {captureExactPreviewAuthorityV2,createExactInteractionRefV2} from "./exactPreviewAuthorityV2";
import {describe,it,expect,vi} from "vitest";
import {createOrderedExactEditV2,type EditHit,type OffsetEdit,type OffsetPairGhostV2,type OffsetPairPortV2} from "./orderedExactEditV2";
import type {InteractiveSessionState} from "../types/blueprint";
import {createExactAuthoringV2,type ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {resolveRawCatalogCommand,type ResolveRawCatalogCommandPorts} from "./commands/dispatch/resolveRawCatalogCommand";
import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./commands/dispatch/runParsedCommandV2";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {SplitPreviewPortV2} from "./splitResultPreviewV2";
const v=(x:number,y:number,z:number)=>({x,y,z});
const frame={origin:v(3,4,5),x_axis:v(0,1,0),y_axis:v(0,0,1),normal:v(1,0,0)};
const hit=(id:string,kind:EditHit["kind"]="curve",owns=()=>true):EditHit=>({kind,id,owns});
function fixture(initial:EditHit[]=[],pairPreview?:OffsetPairPortV2,
    pickedPreview?:Parameters<typeof createOrderedExactEditV2>[0]["pickedPreview"],
    resolveCurve?:Parameters<typeof createOrderedExactEditV2>[0]["resolveCurve"],
    splitPreview?:Parameters<typeof createOrderedExactEditV2>[0]["splitPreview"],
    paintCap?:Parameters<typeof createOrderedExactEditV2>[0]["paintCap"],observeOffsetFrame?:true){
  let mode:InteractiveSessionState|null=null,rev=4,i=0;
  const execute=vi.fn(async(_l:ExactAuthoringLeaseV2,_cmd:Readonly<Record<string,unknown>>):Promise<{kind:string;code?:string;message?:string}>=>({kind:"published"}));
  const peek=vi.fn<Parameters<typeof createOrderedExactEditV2>[0]["peek"]>(async()=>undefined);
  const paint=vi.fn(),clear=vi.fn(),report=vi.fn(),setPicking=vi.fn();
  return {execute,peek,paint,clear,report,setPicking,mode:()=>mode,bump:()=>++rev,tool:createOrderedExactEditV2({
    pairPreview,pickedPreview,splitPreview,resolveCurve,setPicking,paintCap,...(observeOffsetFrame?{observeOffsetFrame}:{}),
    selected:()=>initial,current:()=>({documentId:"d",revision:rev}),
    session:()=>mode,setSession:next=>{mode=next;},clear,report,paint,mint:()=>`fresh${++i}`,peek,execute,
  })};
}
const tick=()=>new Promise(r=>setTimeout(r,0));
describe("Rhino ordered exact commands",()=>{
  it.each(["Explode","X","x"])("previews Rhino %s on preselected curves before the usual Enter",async(command)=>{
    const ghost={lease:{documentId:"d",revision:4},bodies:[],points:[],curves:[{entityId:"fresh1:0:0",
      representation:"line" as const,placement:frame,positions:[[0,0,0],[1,1,1]] as const}]};
    const preview={peek:vi.fn<NonNullable<Parameters<typeof createOrderedExactEditV2>[0]["splitPreview"]>["peek"]>(async()=>ghost),paint:vi.fn()};
    const f=fixture([hit("tilted-loop"),hit("polyline")],undefined,undefined,undefined,preview),cancel=vi.fn();
    const exactV2={locked:()=>true,active:()=>({})},executeParsedBody=vi.fn(),setActivePrompt=vi.fn(),setLastCommand=vi.fn(),start=vi.fn(f.tool.start),log=vi.fn();
    const raw={exactV2,exactEligible:()=>false,rhinoOptionsRef:{current:{units:"m",customAliases:{},appearance:{language:"en"}}},
      setActivePrompt,setLastCommand,lastExecutedRef:{current:null},log} as unknown as ResolveRawCatalogCommandPorts;
    const dispatch={...raw,cplaneRef:{current:WORLD_TOP_CPLANE},documentStore:{session:{}},interactiveSessionRef:{current:null},
      primitiveGate:{reset:vi.fn()},featurePicker:{cancel},solidTool:{cancel},exactSurface:{cancel},
      exactCurveEdit:{cancel,start},executeParsedBody} as unknown as RunParsedCommandV2Ports;
    await resolveRawCatalogCommand(raw,command,false,parsed=>runParsedCommandV2(dispatch,parsed));
    await f.tool.settled();
    expect(setActivePrompt).not.toHaveBeenCalled();
    expect(executeParsedBody).not.toHaveBeenCalled();
    expect(setLastCommand,JSON.stringify(log.mock.calls)).toHaveBeenCalledWith("Explode");
    expect(start).toHaveBeenCalledOnce();
    expect(preview.paint).toHaveBeenLastCalledWith(ghost);
    expect(f.execute).not.toHaveBeenCalled();
    await f.tool.finish();
    expect(f.execute.mock.calls).toEqual([[{documentId:"d",revision:4},{type:"replace_exact",edit:{
      operation:"explode_curves",sources:["tilted-loop","polyline"],output_prefix:"fresh1"}}]]);
    expect(f.execute.mock.calls[0][1]).toBe(preview.peek.mock.lastCall?.[1]);
  });
  it.each([65,257])("keeps all %i preselected B-Reps in one native Explode command",async(count)=>{
    const inputs=Array.from({length:count},(_,i)=>hit(`box-${i}`,"body"));
    const f=fixture(inputs);f.tool.start("Explode","","m",frame);
    expect(f.execute).not.toHaveBeenCalled();await f.tool.finish();
    expect(f.execute.mock.calls).toEqual([[{documentId:"d",revision:4},{type:"replace_exact",edit:{
      operation:"explode_objects",sources:inputs.map(h=>h.id),output_prefix:"fresh1"}}]]);
  });
  it("supports large mixed postselection, removal, toggle and one final Explode",async()=>{
    const inputs=Array.from({length:257},(_,i)=>hit(`root-${i}`,i%2?"curve":"body"));
    const f=fixture();f.tool.start("Explode","","m",frame);
    f.tool.pickGroup(inputs.slice(0,140),"replace");
    f.tool.pickGroup(inputs.slice(140),"add");
    f.tool.pickGroup([inputs[0],inputs[129]],"remove");
    f.tool.pickGroup([inputs[129],inputs[200]],"toggle");
    f.tool.pickGroup([hit("expired","body",()=>false)],"add");
    await f.tool.finish();
    const expected=inputs.filter((_,i)=>![0,129,200].includes(i)).map(h=>h.id).concat(inputs[129].id);
    expect(f.execute.mock.calls).toEqual([[{documentId:"d",revision:4},{type:"replace_exact",edit:{
      operation:"explode_objects",sources:expected,output_prefix:"fresh1"}}]]);
  });
  it.each(["Join","Split","Trim"] as const)("preserves the independent %s 64-input solver limit",async(name)=>{
    const f=fixture(Array.from({length:65},(_,i)=>hit(`operand-${i}`)));f.tool.start(name,"","m",frame);
    expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("64-object limit"));
    await f.tool.finish();expect(f.execute).not.toHaveBeenCalled();
  });
  it("collects postselected curves and polysurfaces, then Enter submits one Explode transaction",async()=>{
    const f=fixture();
    expect(f.tool.start("Explode","","mm",frame)).toBe(true);
    expect(f.report).toHaveBeenLastCalledWith("info","Explode: Select curves or polysurfaces to explode; press Enter.");
    f.tool.pick(hit("elbow"));
    f.tool.pickGroup([hit("rational-polycurve"),hit("solid","body")],"add");
    expect(f.execute).not.toHaveBeenCalled();
    await f.tool.finish();await tick();
    expect(f.execute.mock.calls).toEqual([[{documentId:"d",revision:4},{type:"replace_exact",edit:{
      operation:"explode_objects",sources:["elbow","rational-polycurve","solid"],output_prefix:"fresh1"}}]]);
    expect(f.mode()).toBeNull();
    expect(f.tool.active()).toBe(false);
    expect(f.peek).not.toHaveBeenCalled();
  });
  it("keeps Escape non-mutating and reports a native no-op without a success receipt",async()=>{
    const f=fixture();
    f.tool.start("Explode","","m",frame);f.tool.pick(hit("elbow"));f.tool.cancel();
    expect(await f.tool.finish()).toBe(false);
    expect(f.execute).not.toHaveBeenCalled();
    f.execute.mockResolvedValueOnce({kind:"unchanged"});
    f.tool.start("Explode","","m",frame);f.tool.pick(hit("line"));await f.tool.finish();await tick();
    expect(f.report).toHaveBeenLastCalledWith("info","Explode: no selected object has separate segments or faces.");
  });
  it("collects Join operands without mutating before Enter, including shared surfaces",async()=>{
    for(const kind of ["curve","body"] as const){
      const f=fixture();f.tool.start("Join","","m",frame);
      f.tool.pick(hit("west",kind));await f.tool.finish();expect(f.execute).not.toHaveBeenCalled();
      f.tool.pick(hit("east",kind));await f.tool.finish();await tick();
      expect(f.execute).toHaveBeenCalledWith({documentId:"d",revision:4},{type:"replace_exact",edit:{
        operation:"join",sources:["west","east"],result:"fresh1",chart:frame,closed:false}});
    }
  });
  it("retains exclusive operand picking across idle clicks, then releases on Escape or committed Join",async()=>{
    const f=fixture();
    f.tool.start("Join","","m",frame);f.tool.pick(hit("left"));await f.tool.finish();
    expect(f.setPicking.mock.calls).toEqual([[true]]);
    f.tool.cancel();expect(f.setPicking.mock.calls).toEqual([[true],[false]]);
    f.tool.start("Join","","m",frame);f.tool.pick(hit("left"));f.tool.pick(hit("right"));await f.tool.finish();await tick();
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.setPicking.mock.calls).toEqual([[true],[false],[true],[false]]);
  });
  it("parses Offset Distance with optional spaces around =",()=>{
    const f=fixture([hit("line")]);
    expect(f.tool.start("Offset","Distance = 2","m",frame)).toBe(true);
    expect(f.report).not.toHaveBeenCalledWith("error","Offset: invalid distance.");
  });
  it("honors valid Join preselection but never applies after a selected proof expires",async()=>{
    let valid=true;const f=fixture([hit("a","curve",()=>valid),hit("b")]);
    f.tool.start("Join","","m",frame);valid=false;await f.tool.finish();expect(f.execute).not.toHaveBeenCalled();
    valid=true;f.tool.start("Join","","m",frame);expect(f.execute).not.toHaveBeenCalled();
    await f.tool.finish();expect(f.execute).toHaveBeenCalledTimes(1);
  });
  it("previews the latest Join selection and commits the exact same command with Enter",async()=>{
    const ghost={lease:{documentId:"d",revision:4},bodies:[],curves:[],points:[]},peek=vi.fn<
      NonNullable<Parameters<typeof createOrderedExactEditV2>[0]["splitPreview"]>["peek"]>(async()=>ghost),paint=vi.fn();
    const f=fixture([],undefined,undefined,undefined,{peek,paint});
    f.tool.start("Join","","m",frame);f.tool.pick(hit("a"));await f.tool.settled();
    expect(peek).not.toHaveBeenCalled();
    f.tool.pickGroup([hit("b"),hit("c")],"add");await f.tool.settled();
    expect(peek.mock.lastCall?.[1]).toMatchObject({edit:{sources:["a","b","c"]}});
    f.tool.pickGroup([hit("b")],"remove");await f.tool.settled();
    expect(peek.mock.lastCall?.[1]).toMatchObject({edit:{sources:["a","c"]}});
    expect(paint).toHaveBeenLastCalledWith(ghost);
    expect(f.execute).not.toHaveBeenCalled();
    await f.tool.finish();
    expect(f.execute.mock.lastCall?.[1]).toBe(peek.mock.lastCall?.[1]);
    expect(paint).toHaveBeenLastCalledWith(undefined);
  });
  it.each(["Join","Explode","Split","Trim"] as const)("stages and paints the final %s when Enter arrives with an older preview in flight",async(name)=>{
    const ghost={lease:{documentId:"d",revision:4},bodies:[],curves:[],points:[]};
    let release!:()=>void;
    const older=new Promise<void>(done=>{release=done;});
    const peek=vi.fn<NonNullable<Parameters<typeof createOrderedExactEditV2>[0]["splitPreview"]>["peek"]>()
      .mockImplementationOnce(async()=>{await older;return ghost;}).mockResolvedValue(ghost);
    const port={peek,paint:vi.fn()},initial=name==="Join"?[hit("a"),hit("b")]:[hit("a")];
    const f=fixture(initial,undefined,name==="Trim"?port:undefined,undefined,name==="Trim"?undefined:port);
    f.tool.start(name,"","m",frame);
    if(name==="Split")f.tool.pick(hit("b"));
    if(name==="Trim")f.tool.hoverPicked(hit("b"),v(3,6,8));
    expect(port.peek).toHaveBeenCalledOnce();
    if(name==="Trim")f.tool.pick(hit("b"),v(3,7,9));
    else f.tool.pick(hit("c"));
    const enter=f.tool.finish();
    expect(f.execute).not.toHaveBeenCalled();
    release();await enter;
    expect(peek).toHaveBeenCalledTimes(2);
    expect(peek.mock.lastCall?.[1]).not.toEqual(peek.mock.calls[0][1]);
    expect(f.execute.mock.lastCall?.[1]).toEqual(peek.mock.lastCall?.[1]);
    expect(f.execute).toHaveBeenCalledOnce();
    const shown=port.paint.mock.calls.findIndex(args=>args[0]===ghost);
    expect(shown).toBeGreaterThanOrEqual(0);
    expect(port.paint.mock.invocationCallOrder[shown]).toBeLessThan(f.execute.mock.invocationCallOrder[0]);
  });
  it.each(["Join","Explode"] as const)("commits offscreen curve %s on the original Enter after a real frame opportunity",async(name)=>{
    const ghost={lease:{documentId:"d",revision:4},bodies:[],points:[],curves:[{entityId:"fresh1",
      representation:"line" as const,placement:frame,positions:[[0,0,0],[1,1,1]] as const}]};
    const port={observeFrame:true as const,peek:vi.fn<SplitPreviewPortV2["peek"]>(async()=>ghost),
      paint:vi.fn<SplitPreviewPortV2["paint"]>()};
    const f=fixture([hit("a"),hit("b")],undefined,undefined,undefined,port);
    f.tool.start(name,"","m",frame);
    const enter=f.tool.finish();
    await f.tool.settled();
    expect(f.execute).not.toHaveBeenCalled();
    port.paint.mock.lastCall?.[0]?.frameUnavailable?.();
    await enter;
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute.mock.lastCall?.[1]).toEqual(port.peek.mock.lastCall?.[1]);
  });
  it("keeps Escape non-mutating while an offscreen curve Join awaits its frame",async()=>{
    const ghost={lease:{documentId:"d",revision:4},bodies:[],points:[],curves:[{entityId:"fresh1",
      representation:"line" as const,placement:frame,positions:[[0,0,0],[1,1,1]] as const}]};
    const port={observeFrame:true as const,peek:vi.fn<SplitPreviewPortV2["peek"]>(async()=>ghost),
      paint:vi.fn<SplitPreviewPortV2["paint"]>()};
    const f=fixture([hit("a"),hit("b")],undefined,undefined,undefined,port);
    f.tool.start("Join","","m",frame);
    const enter=f.tool.finish();
    await f.tool.settled();
    const preview=port.paint.mock.lastCall?.[0];
    f.tool.cancel();
    preview?.frameUnavailable?.();
    await enter;
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("keeps native body Join's existing visible confirmation behavior",async()=>{
    const ghost={lease:{documentId:"d",revision:4},points:[],curves:[],bodies:[{bodyId:"fresh1",
      placement:frame,positions:[[0,0,0],[1,0,0],[0,1,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1]] as const,
      indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[]}]};
    const port={observeFrame:true as const,peek:vi.fn<SplitPreviewPortV2["peek"]>(async()=>ghost),
      paint:vi.fn<SplitPreviewPortV2["paint"]>()};
    const f=fixture([hit("a","body"),hit("b","body")],undefined,undefined,undefined,port);
    f.tool.start("Join","","m",frame);
    const enter=f.tool.finish();
    await f.tool.settled();
    const candidate=port.paint.mock.lastCall?.[0];
    candidate?.frameUnavailable?.();await tick();
    expect(f.execute).not.toHaveBeenCalled();
    expect(f.report).toHaveBeenLastCalledWith("info","Join: bring the preview into view or press Esc.");
    candidate?.rendered?.();await enter;
    expect(f.execute).toHaveBeenCalledOnce();
  });
  it("accepts one Split Enter but waits for actual submission of the chosen ghost, not its predecessor",async()=>{
    const ghost={lease:{documentId:"d",revision:4},bodies:[],points:[],curves:[{entityId:"piece",representation:"line" as const,
      placement:frame,positions:[[0,0,0],[1,1,1]] as const}]};
    const port={observeFrame:true as const,peek:vi.fn<SplitPreviewPortV2["peek"]>(async()=>ghost),paint:vi.fn<SplitPreviewPortV2["paint"]>()};
    const f=fixture([hit("rail")],undefined,undefined,undefined,port);
    f.tool.start("Split","","m",frame);
    f.tool.pick(hit("left"));await f.tool.settled();
    const old=port.paint.mock.lastCall?.[0];
    f.tool.pick(hit("right"));const accepted=f.tool.finish();await f.tool.settled();
    const chosen=port.paint.mock.lastCall?.[0];
    expect(f.execute).not.toHaveBeenCalled();
    old?.rendered?.();await Promise.resolve();
    expect(f.execute).not.toHaveBeenCalled();
    expect(chosen?.rendered).toBeTypeOf("function");chosen?.rendered?.();
    await accepted;
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute.mock.lastCall?.[1]).toEqual(port.peek.mock.lastCall?.[1]);
  });
  it.each(["already drawn","unavailable","cancel","no ghost"] as const)("keeps one Split Enter with a %s presentation",async(outcome)=>{
    const ghost={lease:{documentId:"d",revision:4},bodies:[],points:[],curves:[{entityId:"piece",representation:"line" as const,
      placement:frame,positions:[[0,0,0],[1,1,1]] as const}]};
    const port={observeFrame:true as const,peek:vi.fn<SplitPreviewPortV2["peek"]>(async()=>outcome==="no ghost"?undefined:ghost),
      paint:vi.fn<SplitPreviewPortV2["paint"]>()};
    const f=fixture([hit("rail")],undefined,undefined,undefined,port);
    f.tool.start("Split","","m",frame);f.tool.pick(hit("knife"));await f.tool.settled();
    const preview=port.paint.mock.lastCall?.[0];
    if(outcome==="already drawn")preview?.rendered?.();
    const accepted=f.tool.finish();
    if(outcome==="unavailable"){
      expect(f.execute).not.toHaveBeenCalled();
      preview?.frameUnavailable?.();
    }
    if(outcome==="cancel"){f.tool.cancel();preview?.rendered?.();}
    await accepted;
    expect(f.execute).toHaveBeenCalledTimes(outcome==="cancel"?0:1);
    expect(port.peek).toHaveBeenCalledOnce();
  });
  it("commits a certified offscreen Trim on the existing Enter",async()=>{
    const ghost={lease:{documentId:"d",revision:4},bodies:[],points:[],curves:[{entityId:"profile",
      representation:"line" as const,placement:frame,positions:[[2,0,0],[4,0,0]] as const}]};
    const port={observeFrame:true as const,peek:vi.fn<SplitPreviewPortV2["peek"]>(async()=>ghost),
      paint:vi.fn<SplitPreviewPortV2["paint"]>()};
    const f=fixture([hit("knife")],undefined,port);
    f.tool.start("Trim","","m",frame);
    f.tool.pick(hit("profile"),v(3,5,5));await f.tool.settled();
    const enter=f.tool.finish();
    expect(f.execute).not.toHaveBeenCalled();
    port.paint.mock.lastCall?.[0]?.frameUnavailable?.();
    await enter;
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute.mock.lastCall?.[1]).toEqual(port.peek.mock.lastCall?.[1]);
  });
  it("keeps body Split waiting for the existing visible preview",async()=>{
    const ghost={lease:{documentId:"d",revision:4},points:[],curves:[],bodies:[{bodyId:"piece",
      placement:frame,positions:[[0,0,0],[1,0,0],[0,1,0]] as const,normals:[[0,0,1],[0,0,1],[0,0,1]] as const,
      indices:[0,1,2],edges:[],triangleFaceIds:["face"],edgeSegmentIds:[]}]};
    const port={observeFrame:true as const,peek:vi.fn<SplitPreviewPortV2["peek"]>(async()=>ghost),
      paint:vi.fn<SplitPreviewPortV2["paint"]>()};
    const f=fixture([hit("solid","body")],undefined,undefined,undefined,port);
    f.tool.start("Split","","m",frame);f.tool.pick(hit("knife","body"));
    const enter=f.tool.finish();await f.tool.settled();
    const staged=port.paint.mock.lastCall?.[0];
    staged?.frameUnavailable?.();await tick();
    expect(f.execute).not.toHaveBeenCalled();
    staged?.rendered?.();await enter;
    expect(f.execute).toHaveBeenCalledOnce();
  });
  it("cancels the queued final candidate on Escape without writing",async()=>{
    let release!:()=>void;
    const paused=new Promise<void>(done=>{release=done;});
    const port={paint:vi.fn(),peek:vi.fn(async()=>{await paused;return {lease:{documentId:"d",revision:4},bodies:[],curves:[],points:[]};})};
    const f=fixture([hit("rail")],undefined,undefined,undefined,port);
    f.tool.start("Split","","m",frame);f.tool.pick(hit("first"));f.tool.pick(hit("last"));
    const enter=f.tool.finish();
    f.tool.cancel();release();await enter;
    expect(port.peek).toHaveBeenCalledOnce();
    expect(port.paint).toHaveBeenLastCalledWith(undefined);
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("still writes an existing valid Join on one Enter when native preview is unavailable",async()=>{
    const port={paint:vi.fn(),peek:vi.fn(async()=>undefined)};
    const f=fixture([hit("a"),hit("b")],undefined,undefined,undefined,port);
    f.tool.start("Join","","m",frame);await f.tool.finish();
    expect(port.peek).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledOnce();
    expect(port.paint).toHaveBeenLastCalledWith(undefined);
  });
  it("previews the native Extend endpoint on hover and keeps the single-click finish",async()=>{
    const target=hit("rail"),boundary=hit("boundary"),world=v(3,6,7),lease={documentId:"d",revision:4};
    const cache={entityId:"rail",representation:"line" as const,placement:frame,positions:[[0,0,0],[0,3,4]] as const};
    const ghost={lease,bodies:[],points:[],curves:[cache]},peek=vi.fn<
      NonNullable<Parameters<typeof createOrderedExactEditV2>[0]["pickedPreview"]>["peek"]>(async()=>ghost),paint=vi.fn();
    const f=fixture([],undefined,{peek,paint},()=>cache);
    f.tool.start("Extend","","m",frame);f.tool.pick(boundary);
    f.tool.hoverPicked(boundary,world);await f.tool.settled();expect(peek).not.toHaveBeenCalled();
    f.tool.hoverPicked(target,world);await f.tool.settled();
    expect(peek.mock.lastCall?.[1]).toEqual({type:"curve_edit",edits:[{
      operation:"extend_picked",curve:"rail",cutters:["boundary"],chart:frame,pick:[2,2],world_pick:world}]});
    expect(paint).toHaveBeenLastCalledWith(ghost);expect(f.execute).not.toHaveBeenCalled();
    f.tool.hoverPicked();expect(paint).toHaveBeenLastCalledWith(undefined);
    f.tool.hoverPicked(target,world);await f.tool.settled();
    const previews=peek.mock.calls.length;f.tool.pick(target,world);await tick();
    expect(peek).toHaveBeenCalledTimes(previews);
    expect(f.execute.mock.calls).toEqual([[lease,peek.mock.lastCall?.[1]]]);
    expect(f.tool.active()).toBe(false);
  });
  it.each([false,true])("stages the actual Extend click before publishing (Escape=%s)",async cancelled=>{
    const target=hit("rail"),boundary=hit("edge"),world=v(3,6,7),clicked=v(3,6+1e-12,7),lease={documentId:"d",revision:4};
    const cache={entityId:"rail",representation:"line" as const,placement:frame,positions:[[0,0,0],[0,3,4]] as const};
    const ghost={lease,bodies:[],points:[],curves:[cache]};
    let resolve!:()=>void;
    const final=new Promise<void>(ok=>{resolve=ok;});
    const paint=vi.fn(),peek=vi.fn<NonNullable<Parameters<typeof createOrderedExactEditV2>[0]["pickedPreview"]>["peek"]>()
      .mockResolvedValueOnce(ghost).mockImplementationOnce(async()=>{await final;return ghost;});
    const f=fixture([],undefined,{peek,paint},()=>cache);
    f.tool.start("Extend","","m",frame);f.tool.pick(boundary);f.tool.hoverPicked(target,world);await f.tool.settled();
    f.tool.pick(target,clicked);
    const actual=peek.mock.lastCall?.[1];
    expect(actual).toMatchObject({edits:[{world_pick:clicked}]});
    expect(peek).toHaveBeenCalledTimes(2);
    expect(f.execute).not.toHaveBeenCalled();
    if(cancelled)f.tool.cancel(false);
    resolve();await f.tool.settled();await tick();
    if(cancelled)expect(f.execute).not.toHaveBeenCalled();
    else expect(f.execute.mock.lastCall?.[1]).toBe(actual);
    expect(paint).toHaveBeenLastCalledWith(undefined);
  });
  it("freezes Split targets before cutters; point entities and free picked points are distinct",async()=>{
    const f=fixture();f.tool.start("Split","","m",frame);f.tool.pick(hit("wall","body"));f.tool.pick(hit("axis"));
    expect(f.execute).not.toHaveBeenCalled();await f.tool.finish();f.tool.pick(hit("blade"));f.tool.pick(hit("pt","point"));
    expect(f.tool.text("Point")).toBe(true);f.mode()?.exactCurveConstruction?.point([6,7,8]);await f.tool.finish();
    expect(f.execute.mock.calls[0][1]).toEqual({type:"replace_exact",edit:{operation:"split_batch",targets:["wall","axis"],cutters:["blade","pt"],
      points:[v(6,7,8)],chart:frame,output_prefix:"fresh1"}});expect(f.mode()).toBeNull();
  });
  it("retires a Split Point preview through the interactive-session cancel route",async()=>{
    const ghost={lease:{documentId:"d",revision:4},bodies:[],points:[],curves:[]};
    const paint=vi.fn(),peek=vi.fn(async()=>ghost);
    const f=fixture([hit("target")],undefined,undefined,undefined,{paint,peek});
    f.tool.start("Split","","m",frame);f.tool.text("Point");
    const input=f.mode()!;
    input.exactCurveConstruction!.point([3,6,8]);await f.tool.settled();
    expect(paint).toHaveBeenLastCalledWith(ghost);
    input.exactDocumentCancel!();
    expect(paint).toHaveBeenLastCalledWith(undefined);
    expect(f.mode()).toBeNull();expect(f.tool.active()).toBe(false);
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("does not substitute a selection ID for the physical Trim/Extend click; queues one atomic edit",async()=>{
    for(const name of ["Trim","Extend"] as const){
      const f=fixture();f.tool.start(name,"","m",frame);f.tool.pick(hit("blade"));await f.tool.finish();
      f.tool.pick(hit("absent"));f.tool.pick(hit("one"),v(3,6,8));f.tool.pick(hit("two"),v(3,1,2));
      expect(f.execute).not.toHaveBeenCalled();await f.tool.finish();await tick();
      expect(f.execute).toHaveBeenCalledTimes(1);
      expect(f.execute.mock.calls[0][1]).toEqual({type:"curve_edit",edits:(name==="Trim"?["one","two"]:["one"]).map((curve,i)=>({
        operation:name==="Trim"?"trim_picked":"extend_picked",curve,cutters:["blade"],pick:i?[-3,-3]:[2,3],chart:frame,
        ...(name==="Trim"?{output_prefix:"fresh1:"+i}:{})}))});
    }
  });
  it("groups multiple clicked Trim segments on an original source instead of editing stale descendants",async()=>{
    const f=fixture([hit("cut")]);f.tool.start("Trim","","m",frame);
    f.tool.pick(hit("a"),v(3,2,8));f.tool.pick(hit("a"),v(3,9,3));f.tool.pick(hit("a"),v(3,9,3));
    await f.tool.finish();expect(f.execute.mock.calls[0][1]).toMatchObject({edits:[{curve:"a",pick:[-2,3],additional_picks:[[5,-2]]}]});
  });
  it.each(["conic_polyline","nurbs_polyline"] as const)(
    "sends the actual native %s Trim hits even when opposite sides share one chart point",async representation=>{
    const stage=vi.fn<NonNullable<Parameters<typeof createOrderedExactEditV2>[0]["pickedPreview"]>["peek"]>(async()=>undefined);
    const placement={origin:v(-2,4,7),x_axis:v(1,0,0),y_axis:v(0,1,0),normal:v(0,0,1)};
    const positions=representation==="nurbs_polyline"?
      [[0,0,0],[10,0,0],[10,4,0],[0,4,0],[0,0,0]] as const:
      [[0,2,0],[5,-3,0],[10,2,0],[5,7,0],[0,2,0]] as const;
    const f=fixture([],undefined,{peek:stage,paint:vi.fn()},id=>id==="target"?
      {entityId:id,representation,placement,positions}:undefined);
    const cut=hit("blade"),target=hit("target"),front=v(8,6,7),back=v(-2,6,7);
    f.tool.start("Trim","","m",frame);
    f.tool.pick(cut);
    await f.tool.finish();
    const edit={operation:"trim_picked",curve:"target",cutters:["blade"],chart:frame,pick:[2,2],output_prefix:"fresh1:0"};
    for(const world of [front,back]){
      f.tool.hoverPicked(target,world);
      await f.tool.settled();
      expect(stage.mock.calls[stage.mock.calls.length-1]?.[1]).toEqual({type:"curve_edit",edits:[{...edit,world_picks:[world]}]});
    }
    f.tool.pick(target,front);
    f.tool.pick(target,back);
    await f.tool.settled();
    const command={type:"curve_edit",edits:[{...edit,additional_picks:[[2,2]],world_picks:[front,back]}]};
    expect(stage.mock.calls[stage.mock.calls.length-1]?.[1]).toEqual(command);
    expect(f.execute).not.toHaveBeenCalled();
    await f.tool.finish();
    expect(f.execute.mock.calls).toEqual([[{documentId:"d",revision:4},command]]);
  });
  it.each(["Front","Right"] as const)("preserves distinct %s line Trim hits with one chart UV",async pane=>{
    const chart={origin:v(0,0,0),x_axis:v(1,0,0),y_axis:v(0,1,0),normal:v(0,0,1)};
    const x=pane==="Front"?0:4,y=pane==="Front"?4:0;
    const placement={origin:v(x,y,1),x_axis:v(0,0,1),y_axis:v(0,1,0),normal:v(-1,0,0)};
    const stage=vi.fn<SplitPreviewPortV2["peek"]>(async()=>undefined);
    const f=fixture([],undefined,{peek:stage,paint:vi.fn()},id=>id==="rail"?
      {entityId:id,representation:"line",placement,positions:[[-7,0,0],[5,0,0]]}:undefined);
    const target=hit("rail"),below=v(x,y,-3),above=v(x,y,3);
    const edit={operation:"trim_picked",curve:"rail",cutters:["blade"],chart,pick:[x,y],output_prefix:"fresh1:0"};
    f.tool.start("Trim","","m",chart);
    f.tool.pick(hit("blade"));await f.tool.finish();
    for(const world of [below,above]){
      f.tool.hoverPicked(target,world);await f.tool.settled();
      expect(stage.mock.lastCall?.[1]).toEqual({type:"curve_edit",edits:[{...edit,world_picks:[world]}]});
    }
    f.tool.pick(target,below);
    f.tool.pick(target,above);
    await f.tool.settled();
    const command={type:"curve_edit",edits:[{...edit,additional_picks:[[x,y]],world_picks:[below,above]}]};
    expect(stage.mock.lastCall?.[1]).toEqual(command);
    expect(f.execute).not.toHaveBeenCalled();
    await f.tool.finish();
    expect(f.execute.mock.calls).toEqual([[{documentId:"d",revision:4},command]]);
  });
  it("keeps the ordinary in-plane line Trim on its original UV route",async()=>{
    const chart={origin:v(0,0,0),x_axis:v(1,0,0),y_axis:v(0,1,0),normal:v(0,0,1)};
    const stage=vi.fn<NonNullable<Parameters<typeof createOrderedExactEditV2>[0]["pickedPreview"]>["peek"]>(async()=>undefined);
    const f=fixture([],undefined,{peek:stage,paint:vi.fn()},id=>id==="rail"?
      {entityId:id,representation:"line",placement:chart,positions:[[0,0,0],[4,0,0]]}:undefined);
    const target=hit("rail"),world=v(3,0,0);
    f.tool.start("Trim","","m",chart);f.tool.pick(hit("blade"));await f.tool.finish();
    f.tool.hoverPicked(target,world);await f.tool.settled();
    const command={type:"curve_edit",edits:[{operation:"trim_picked",curve:"rail",cutters:["blade"],
      chart,pick:[3,0],output_prefix:"fresh1:0"}]};
    expect(stage.mock.calls[stage.mock.calls.length-1]?.[1]).toEqual(command);
    f.tool.pick(target,world);await f.tool.finish();
    expect(f.execute.mock.calls).toEqual([[{documentId:"d",revision:4},command]]);
  });
  it("extends the actual picked end of an edge-on curve immediately after boundary selection",async()=>{
    for(const representation of ["line","conic_polyline"] as const){
      const positions=[[0,0,0],[0,2,4]] as const;
      const world=v(-2,6,7);
      const f=fixture([],undefined,undefined,id=>id==="target"?{entityId:id,representation,placement:frame,positions}:undefined);
      f.tool.start("Extend","","m",frame);
      f.tool.pick(hit("boundary"));
      await f.tool.finish();
      expect(f.execute).not.toHaveBeenCalled();
      f.tool.pick(hit("target"),world);
      await tick();
      expect(f.execute).toHaveBeenCalledTimes(1);
      expect(f.execute.mock.calls[0][1]).toMatchObject({edits:[{
        operation:"extend_picked",curve:"target",cutters:["boundary"],pick:[2,2],world_pick:world,
      }]});
    }
  });
  it("replaces only the active stage and respects add/remove/toggle without silently filtering mixed groups",async()=>{
    const f=fixture();f.tool.start("Split","","m",frame);
    f.tool.pickGroup([hit("old")],"replace");f.tool.pickGroup([hit("final")],"replace");
    f.tool.pickGroup([hit("bad","point"),hit("other")],"replace"); // incompatible: previous selection survives
    f.tool.pickGroup([hit("added")],"add");f.tool.pickGroup([hit("added")],"remove");await f.tool.finish();
    f.tool.pickGroup([hit("x"),hit("y")],"replace");f.tool.pickGroup([hit("z")],"replace");
    f.tool.pickGroup([hit("p","point")],"add");f.tool.pickGroup([hit("z")],"toggle");
    await f.tool.finish();expect(f.execute.mock.calls[0][1]).toMatchObject({edit:{targets:["final"],cutters:["p"]}});
  });
  it("revokes all staged picks if the input plane or command generation changes",async()=>{
    let live=true;const f=fixture();f.tool.start("Trim","","m",frame,()=>live);
    f.tool.pick(hit("blade"));await f.tool.finish();f.tool.pick(hit("source"),v(3,4,5));live=false;
    await f.tool.finish();expect(f.execute).not.toHaveBeenCalled();expect(f.tool.active()).toBe(false);
  });
  it("refuses an oversized marquee as a unit and limits cutters plus free points together to 64",async()=>{
    const f=fixture();f.tool.start("Split","","m",frame);
    f.tool.pick(hit("original"));f.tool.pickGroup(Array.from({length:65},(_,i)=>hit("target"+i)),"replace");
    await f.tool.finish();f.tool.pickGroup(Array.from({length:63},(_,i)=>hit("curve"+i)),"replace");
    f.tool.text("Point");const mode=f.mode()!.exactCurveConstruction!;
    mode.point([1,2,3]);mode.point([4,5,6]);expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("64"));
    await f.tool.finish();expect(f.execute.mock.calls[0][1]).toMatchObject({edit:{targets:["original"],points:[v(1,2,3)]}});
  });
  it("invalidates staged inputs on document change and Escape",async()=>{
    const f=fixture([hit("cutter")]);f.tool.start("Trim","","m",frame);f.tool.pick(hit("target"),v(3,6,7));f.bump();
    await f.tool.finish();expect(f.execute).not.toHaveBeenCalled();expect(f.tool.active()).toBe(false);
    f.tool.start("Extend","","m",frame);f.tool.pick(hit("target"),v(3,6,7));f.tool.cancel();
    expect(await f.tool.finish()).toBe(false);expect(f.execute).not.toHaveBeenCalled();
  });
  it("sends separate immutable native hover and commit requests using the chosen offset side and units",async()=>{
    const f=fixture([hit("profile")]);f.tool.start("Offset","","mm",frame);
    f.mode()!.exactCurveConstruction!.point([3,6,5]);expect(f.execute).not.toHaveBeenCalled();
    f.mode()!.exactCurveConstruction!.text("250 mm");
    expect(f.mode()!.options.Distance).toBe("250 mm");
    f.mode()!.exactCurveConstruction!.hover!([3,6,5]);await tick();
    expect(f.peek.mock.calls[0][1].edits[0]).toMatchObject({operation:"offset_picked",curve:"profile",distance:.25,pick:[2,0]});
    expect(f.execute).not.toHaveBeenCalled();f.mode()!.exactCurveConstruction!.text("ThroughPoint");
    f.mode()!.exactCurveConstruction!.point([3,1,5]);await tick();
    expect(f.execute.mock.calls[0][1]).toMatchObject({type:"curve_edit",edits:[{distance:null,pick:[-3,0]}]});
  });
  it("collects multiple Extend boundaries until Enter without consuming the first item of a marquee",async()=>{
    const f=fixture();f.tool.start("Extend","","m",frame);
    f.tool.pickGroup([hit("one"),hit("two")],"replace");
    f.tool.pickGroup([hit("three")],"add");
    await f.tool.finish();
    expect(f.execute).not.toHaveBeenCalled();
    f.tool.pick(hit("target"),v(3,6,8));await tick();
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute.mock.calls[0][1]).toMatchObject({edits:[{
      operation:"extend_picked",curve:"target",cutters:["one","two","three"],pick:[2,3],
    }]});
  });
  it("supports two-click Extend without requiring Enter between boundary and target curve",async()=>{
    const f=fixture();f.tool.start("Extend","","m",frame);
    f.tool.pick(hit("boundary"));
    f.tool.pick(hit("target"),v(3,6,8));
    await tick();
    expect(f.execute).toHaveBeenCalledTimes(1);
    expect(f.execute.mock.calls[0][1]).toEqual({
      type:"curve_edit",
      edits:[{operation:"extend_picked",curve:"target",cutters:["boundary"],pick:[2,3],chart:frame}],
    });
  });
  it("draws Offset from the native receipt, with only cursor guides for fixed distance and ThroughPoint",async()=>{
    let mode:InteractiveSessionState|null=null;
    const topFrame={origin:v(0,0,0),x_axis:v(1,0,0),y_axis:v(0,1,0),normal:v(0,0,1)};
    const curveCache={
      entityId:"profile",
      representation:"line" as const,
      placement:topFrame,
      positions:[[0,0,0],[10,0,0]] as readonly [[number,number,number],[number,number,number]],
    };
    const lease={documentId:"d",revision:4};
    const paint=vi.fn(),execute=vi.fn(async()=>({kind:"published"}));
    const native={lease,cache:{...curveCache,entityId:"fresh1:1",
      positions:[[0,-4,0],[10,-4,0]] as readonly [[number,number,number],[number,number,number]]}};
    const peek=vi.fn(async(_lease:ExactAuthoringLeaseV2,_cmd:OffsetEdit)=>native);
    const tool=createOrderedExactEditV2({
      selected:()=>[hit("profile")],
      current:()=>lease,
      session:()=>mode,
      setSession:next=>{mode=next;},
      clear:vi.fn(),report:vi.fn(),paint,mint:()=>"fresh1",peek,execute,
      resolveCurve:id=>id==="profile"?curveCache:undefined,
    });
    tool.start("Offset","","m",topFrame);
    // Keep the source highlight and distance guide while selecting options.
    const p0=mode!.exactCurveConstruction!.preview([5,3,0]);
    expect(p0?.curves).toHaveLength(1);
    expect(p0?.guideLines).toEqual([{from:[5,0,0],to:[5,3,0],dashed:true}]);
    expect(p0?.dimensionLabel).toContain("3");
    // Fixed distance mode
    mode!.exactCurveConstruction!.text("2");
    const pFixed=mode!.exactCurveConstruction!.preview([5,5,0]);
    expect(pFixed?.curves).toHaveLength(1);
    expect(pFixed?.guideLines).toEqual([{from:[5,0,0],to:[5,5,0],dashed:true}]);
    expect(pFixed?.dimensionLabel).toContain("2");
    // Mouse-driven ThroughPoint mode
    mode!.exactCurveConstruction!.text("ThroughPoint");
    const pThrough=mode!.exactCurveConstruction!.preview([5,-4,0]);
    expect(pThrough?.curves).toHaveLength(1);
    expect(pThrough?.guideLines).toEqual([{from:[5,0,0],to:[5,-4,0],dashed:true}]);
    expect(pThrough?.dimensionLabel).toContain("4");
    mode!.exactCurveConstruction!.hover!([5,-4,0]);await tool.settled();
    expect(paint).toHaveBeenLastCalledWith({lease,bodies:[],curves:[native.cache],points:[]});expect(execute).not.toHaveBeenCalled();
    mode!.exactCurveConstruction!.point([5,-4,0]);await tick();
    expect(peek).toHaveBeenCalledOnce();
    expect(execute).toHaveBeenCalledWith(lease,peek.mock.lastCall?.[1]);
  });
  it("refreshes the exact Offset under a stationary cursor as distance, corner and ThroughPoint change",async()=>{
    const f=fixture([hit("source")]);
    f.tool.start("Offset","","m",frame);
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await f.tool.settled();
    expect(f.peek).not.toHaveBeenCalled();
    for(const [option,expected] of [
      ["Distance=2m",{distance:2}],
      ["Distance=0.5m",{distance:.5}],
      ["Corner=Round",{distance:.5,corner:"round"}],
      ["ThroughPoint",{distance:null,corner:"round"}],
    ] as const){
      f.mode()!.exactCurveConstruction!.text(option);await f.tool.settled();
      expect(f.peek.mock.lastCall?.[1].edits[0]).toMatchObject({pick:[1,3],...expected});
    }
    expect(f.peek).toHaveBeenCalledTimes(4);
    expect(f.execute).not.toHaveBeenCalled();
    f.mode()!.exactCurveConstruction!.point([3,5,8]);await tick();
    expect(f.peek).toHaveBeenCalledTimes(4);
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute.mock.lastCall?.[1]).toBe(f.peek.mock.lastCall?.[1]);
  });
  it("does not turn the command line's default or expired cursor into an Offset pick",async()=>{
    const f=fixture([hit("source")]);
    f.tool.start("Offset","","m",frame);
    f.mode()!.exactCurveConstruction!.text("Distance=2m",[0,0,0]);await f.tool.settled();
    expect(f.peek).not.toHaveBeenCalled();
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await f.tool.settled();
    expect(f.peek.mock.lastCall?.[1].edits[0]).toMatchObject({pick:[1,3],distance:2});
    f.mode()!.exactCurveConstruction!.hoverInvalid?.();
    f.mode()!.exactCurveConstruction!.text("Distance=500mm",[3,5,8]);await f.tool.settled();
    expect(f.peek).toHaveBeenCalledTimes(1);
    expect(f.execute).not.toHaveBeenCalled();
    f.mode()!.exactCurveConstruction!.hover!([3,6,8]);await f.tool.settled();
    expect(f.peek.mock.lastCall?.[1].edits[0]).toMatchObject({pick:[2,3],distance:.5});
  });
  it.each(["no-hover","changed-click","cancel"] as const)("stages the exact single-side Offset click (%s)",async path=>{
    const f=fixture([hit("rail")]);f.tool.start("Offset","Distance=2m","m",frame);
    const mode=f.mode()!,point=mode.exactCurveConstruction!;
    if(path!=="no-hover"){point.hover!([3,5,7]);await f.tool.settled();}
    let release!:()=>void;
    const final=new Promise<void>(ok=>{release=ok;});
    f.peek.mockImplementationOnce(async()=>{await final;return undefined;});
    point.point([3,6,7]);await tick();
    const exact=f.peek.mock.lastCall?.[1];
    expect(exact).toMatchObject({edits:[{pick:[2,2],curve:"rail",distance:2}]});
    expect(f.peek).toHaveBeenCalledTimes(path==="no-hover"?1:2);
    expect(f.execute).not.toHaveBeenCalled();
    if(path==="cancel")mode.exactDocumentCancel!();
    release();await f.tool.settled();await tick();
    if(path==="cancel")expect(f.execute).not.toHaveBeenCalled();
    else expect(f.execute.mock.lastCall?.[1]).toBe(exact);
  });
  it("does not write a changed Offset side until that exact new side is drawn",async()=>{
    const lease={documentId:"d",revision:4};
    const receipt=(y:number)=>({lease,cache:{entityId:"fresh1:1",representation:"line" as const,
      placement:frame,positions:[[0,y,0],[1,y,0]] as const}});
    const f=fixture([hit("rail")],undefined,undefined,undefined,undefined,undefined,true);
    f.peek.mockResolvedValueOnce(receipt(2)).mockResolvedValueOnce(receipt(-2));
    f.tool.start("Offset","Distance=2m","m",frame);
    const point=f.mode()!.exactCurveConstruction!;
    point.hover!([3,5,7]);await f.tool.settled();
    const old=f.paint.mock.lastCall?.[0];
    point.point([3,5,3]);await f.tool.settled();await tick();
    const final=f.paint.mock.lastCall?.[0];
    expect(f.execute).not.toHaveBeenCalled();
    expect(final?.curves).toEqual([receipt(-2).cache]);
    expect(old?.rendered).toBeTypeOf("function");old.rendered();await tick();
    expect(f.execute).not.toHaveBeenCalled();
    expect(final?.rendered).toBeTypeOf("function");final.rendered();await tick();
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(lease,f.peek.mock.lastCall?.[1]);
  });
  it.each(["drawn","unavailable","cancelled"] as const)("resolves one Offset click when its preview is %s",async state=>{
    const lease={documentId:"d",revision:4};
    const f=fixture([hit("rail")],undefined,undefined,undefined,undefined,undefined,true);
    f.peek.mockResolvedValue({lease,cache:{entityId:"fresh1:1",representation:"line",placement:frame,positions:[[0,2,0],[1,2,0]]}});
    f.tool.start("Offset","Distance=2m","m",frame);
    const mode=f.mode()!,input=mode.exactCurveConstruction!,side:[number,number,number]=[3,5,7];
    input.hover!(side);await f.tool.settled();
    const ghost=f.paint.mock.lastCall?.[0];
    if(state==="drawn")ghost.rendered();
    input.point(side);
    if(state==="unavailable"){
      expect(f.execute).not.toHaveBeenCalled();
      ghost.frameUnavailable();
    }
    if(state==="cancelled"){mode.exactDocumentCancel!();ghost.rendered();}
    await tick();
    expect(f.peek).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledTimes(state==="cancelled"?0:1);
  });
});

describe("Offset Cap uses one native closed result",()=>{
  const lease={documentId:"d",revision:4};
  const paintCap=()=>vi.fn<NonNullable<Parameters<typeof createOrderedExactEditV2>[0]["paintCap"]>>();
  const closed={lease,cache:{entityId:"fresh1:1",representation:"nurbs_polyline" as const,placement:frame,
    positions:[[0,0,0],[3,0,0],[3,1,0],[0,1,0],[0,0,0]] as const}};
  it.each(["Flat","Round"])("Cap=%s bypasses the two-output pair and commits the staged exact candidate",async label=>{
    const paint=paintCap();
    const f=fixture([hit("source")],undefined,undefined,undefined,undefined,paint);
    f.peek.mockResolvedValue(closed);
    f.tool.start("Offset",`Distance = 2 m BothSides=Yes Cap=${label}`,"m",frame);
    expect(f.mode()?.options?.Cap).toBe(label);
    const mode=f.mode()!.exactCurveConstruction!;
    mode.hover!([3,5,7]);await f.tool.settled();
    const edit=f.peek.mock.lastCall?.[1];
    expect(edit?.edits[0]).toMatchObject({curve:"source",distance:2,cap:label.toLowerCase()});
    expect(edit?.edits[0].both_sides).toBeUndefined();
    const shown=paint.mock.lastCall?.[0]!;
    expect(shown.curves).toEqual([closed.cache]);
    mode.point([3,6,7]);await tick();
    expect(f.peek).toHaveBeenCalledTimes(1);
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(lease,edit);
  });
  it.each(["Flat","Round"] as const)("Cap=%s waits for the real final-click frame without another confirmation",async label=>{
    const paint=paintCap();
    const f=fixture([hit("source")],undefined,undefined,undefined,undefined,paint,true);
    f.peek.mockResolvedValue(closed);
    f.tool.start("Offset",`Distance=1m Cap=${label}`,"m",frame);
    f.mode()!.exactCurveConstruction!.point([3,6,7]);
    await f.tool.settled();await tick();
    expect(f.execute).not.toHaveBeenCalled();
    paint.mock.lastCall?.[0]?.rendered?.();
    await tick();
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(lease,f.peek.mock.lastCall?.[1]);
  });
  it("gives the confirmed cap a current offscreen opportunity, without making the user pan",async()=>{
    const paint=paintCap();
    const f=fixture([hit("source")],undefined,undefined,undefined,undefined,paint,true);
    f.peek.mockResolvedValue(closed);
    f.tool.start("Offset","Distance=1m Cap=Flat","m",frame);
    const mode=f.mode()!.exactCurveConstruction!;
    mode.hover!([3,5,7]);await f.tool.settled();
    const hover=paint.mock.lastCall?.[0];
    hover?.frameUnavailable?.();
    mode.point([3,6,7]);await tick();
    expect(f.execute).not.toHaveBeenCalled();
    const final=paint.mock.lastCall?.[0];
    expect(final).not.toBe(hover);
    final?.frameUnavailable?.();
    await tick();
    expect(f.execute).toHaveBeenCalledOnce();
  });
  it("ThroughPoint only accepts the last native cap frame and Escape retires it",async()=>{
    const paint=paintCap();
    const f=fixture([hit("source")],undefined,undefined,undefined,undefined,paint,true);
    f.peek.mockResolvedValue(closed);
    f.tool.start("Offset","ThroughPoint Cap=Round","m",frame);
    const mode=f.mode()!.exactCurveConstruction!;
    mode.hover!([3,5,7]);await f.tool.settled();
    const hover=paint.mock.lastCall?.[0];
    hover?.rendered?.();
    mode.point([3,6,7]);await f.tool.settled();await tick();
    const final=paint.mock.lastCall?.[0];
    expect(final).not.toBe(hover);
    expect(f.peek.mock.lastCall?.[1].edits[0].pick).toEqual([2,2]);
    hover?.rendered?.();
    expect(f.execute).not.toHaveBeenCalled();
    f.mode()!.exactDocumentCancel!();
    final?.rendered?.();await tick();
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("ThroughPoint stages the final cap click and Esc cancels while the native peek is pending",async()=>{
    const paint=paintCap();
    const f=fixture([hit("source")],undefined,undefined,undefined,undefined,paint);
    f.peek.mockResolvedValue(closed);
    f.tool.start("Offset","ThroughPoint Cap=Round","m",frame);
    const mode=f.mode()!.exactCurveConstruction!;
    mode.hover!([3,5,7]);await f.tool.settled();
    expect(paint.mock.lastCall?.[0]?.curves).toEqual([closed.cache]);
    let release!:()=>void;
    const pending=new Promise<void>(ok=>{release=ok;});
    f.peek.mockImplementationOnce(async()=>{await pending;return closed;});
    mode.point([3,6,7]);await tick();
    expect(f.peek.mock.lastCall?.[1].edits[0]).toMatchObject({pick:[2,2],distance:null,cap:"round"});
    expect(f.execute).not.toHaveBeenCalled();
    f.mode()!.exactDocumentCancel!();
    release();await f.tool.settled();await tick();
    expect(f.execute).not.toHaveBeenCalled();
    expect(paint).toHaveBeenLastCalledWith(undefined);
  });
  it("a missing display receipt does not impose another confirmation on a native cap",async()=>{
    const paint=paintCap();
    const f=fixture([hit("source")],undefined,undefined,undefined,undefined,paint);
    f.tool.start("Offset","Distance=1m Cap=Flat","m",frame);
    f.mode()!.exactCurveConstruction!.point([3,6,7]);await f.tool.settled();await tick();
    expect(f.peek).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(lease,f.peek.mock.lastCall?.[1]);
  });
  it("changes cap kind using the current cursor without an extra pick",async()=>{
    const paint=paintCap();
    const f=fixture([hit("source")],undefined,undefined,undefined,undefined,paint);
    f.peek.mockResolvedValue(closed);
    f.tool.start("Offset","Distance=1m","m",frame);
    f.mode()!.exactCurveConstruction!.hover!([3,5,7]);await f.tool.settled();
    f.mode()!.exactCurveConstruction!.text("Cap=Round",[3,5,7]);await f.tool.settled();
    expect(f.mode()?.options?.Cap).toBe("Round");
    expect(f.peek.mock.lastCall?.[1].edits[0].cap).toBe("round");
    expect(f.execute).not.toHaveBeenCalled();
    f.mode()!.exactCurveConstruction!.text("Cap=None",[3,5,7]);await f.tool.settled();
    expect(f.peek.mock.lastCall?.[1].edits[0].cap).toBeUndefined();
  });
});

describe("paired Offset with real-output acknowledgement",()=>{
  const loose:EditHit={...hit("rail"),offsetSource:()=>"loose"};
  function staged(c:OffsetEdit,generation=1){
    const base={documentId:"d",revision:4},owner=c.edits[0].output_prefix;
    const outputs=[1,2].map(i=>({id:owner+":"+i,kind:"curve" as const}));
    return {lease:{...base,owner,outputs,generation},projection:{...base,caches:[],unavailable:[],undoDepth:4,redoDepth:0,
      curveCaches:outputs.map(o=>({entityId:o.id,placement:frame,representation:"line" as const,positions:[[0,0,0],[1,0,0]] as const}))},
      side:vi.fn<NonNullable<OffsetPairGhostV2["side"]>>(async()=>"same"),mark:vi.fn(()=>true),cancel:vi.fn(async()=>({kind:"unchanged"})),commit:vi.fn(async()=>({kind:"published"}))};
  }
  const adapter=()=>({capture:vi.fn<OffsetPairPortV2["capture"]>(()=>()=>true),peek:vi.fn<OffsetPairPortV2["peek"]>(async(_l,c)=>staged(c)),show:vi.fn<OffsetPairPortV2["show"]>(),clear:vi.fn()});
  const pick=(f:ReturnType<typeof fixture>)=>f.mode()!.exactCurveConstruction!.point([3,5,8]);
  async function startInline(f:ReturnType<typeof fixture>,command:string){
    const cancel=vi.fn(),exactV2={locked:()=>true,active:()=>({})},executeParsedBody=vi.fn(),setActivePrompt=vi.fn(),start=vi.fn(f.tool.start);
    const view:KernelReadProjectionV2={documentId:"d",revision:4,undoDepth:4,redoDepth:0,caches:[],unavailable:[],
      curveCaches:[{entityId:"rail",representation:"line",placement:frame,positions:[[0,0,0],[8,0,0]]}]};
    const raw={exactV2,exactEligible:()=>false,currentExactProjection:()=>view,
      rhinoOptionsRef:{current:{units:"mm",customAliases:{},appearance:{language:"en"}}},
      setActivePrompt,setLastCommand:vi.fn(),lastExecutedRef:{current:null},log:vi.fn()} as unknown as ResolveRawCatalogCommandPorts;
    const dispatch={...raw,cplaneRef:{current:WORLD_TOP_CPLANE},documentStore:{session:{},getKernelReadProjectionV2:()=>view},
      interactiveSessionRef:{current:null},primitiveGate:{reset:vi.fn()},featurePicker:{cancel},solidTool:{cancel},
      exactSurface:{cancel},exactCurveEdit:{cancel,start},executeParsedBody} as unknown as RunParsedCommandV2Ports;
    await resolveRawCatalogCommand(raw,command,false,parsed=>runParsedCommandV2(dispatch,parsed));
    expect(start).toHaveBeenCalledOnce();
    expect(executeParsedBody).not.toHaveBeenCalled();
    expect(setActivePrompt).not.toHaveBeenCalled();
  }
  it("dispatches Rhino _Cap without modifying the catalog or using the pair receipt",async()=>{
    const port=adapter(),paint=vi.fn(),f=fixture([loose],port,undefined,undefined,undefined,paint);
    f.peek.mockResolvedValue({lease:{documentId:"d",revision:4},cache:{entityId:"fresh1:1",
      representation:"nurbs_polyline",placement:frame,positions:[[0,0,0],[1,0,0],[0,0,0]]}});
    await startInline(f,"_Offset _Distance = 100 cm _BothSides=Yes _Cap = Round");
    expect(f.mode()?.options).toMatchObject({Cap:"Round",Distance:"1000 mm"});
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await f.tool.settled();
    expect(paint.mock.lastCall?.[0].curves.map((c:{entityId:string})=>c.entityId)).toEqual(["fresh1:1"]);
    expect(port.peek).not.toHaveBeenCalled();
    expect(f.execute).not.toHaveBeenCalled();
    pick(f);await tick();
    expect(f.execute.mock.lastCall?.[1]).toBe(f.peek.mock.lastCall?.[1]);
  });
  it.each(["Offset BothSides=Yes Distance=1m","_Offset _Distance = 100 cm _BothSides = Yes"])(
    "starts %s through the Rhino parser and commits the native pair after one click",async command=>{
      const port=adapter(),f=fixture([loose],port);
      await startInline(f,command);
      expect(f.mode()?.options).toMatchObject({BothSides:"Yes",Distance:"1000 mm",ThroughPoint:"No"});
      expect(f.mode()?.prompt).toBe("Click the offset side.");
      pick(f);await tick();
      expect(port.peek).toHaveBeenCalledOnce();
      expect(port.peek.mock.calls[0][1].edits[0]).toMatchObject({curve:"rail",distance:1,both_sides:true});
      const [g,drawn]=port.show.mock.calls[0];
      expect(g.commit).not.toHaveBeenCalled();
      drawn(["fresh1:1","fresh1:2"],g.projection);await tick();
      expect(g.commit).toHaveBeenCalledOnce();
      expect(f.execute).not.toHaveBeenCalled();
    });
  it.each([
    ["Offset 250",.25],
    ["Offset BothSides=No 250 mm",.25],
    ["Offset ThroughPoint",null],
    ["Offset BothSides=No _ThroughPoint=Yes",null],
    ["Offset ThroughPoint=No Distance=1m",1],
  ] as const)("preserves %s when the user picks the source after starting",async(command,distance)=>{
    const f=fixture();await startInline(f,command);
    expect(f.mode()).toBeNull();
    f.tool.pick(loose);
    expect(f.mode()?.options.ThroughPoint).toBe(distance===null?"Yes":"No");
    pick(f);await tick();
    expect(f.execute).toHaveBeenCalledOnce();
    const edit=(f.execute.mock.calls[0][1] as OffsetEdit).edits[0];
    expect(edit.distance).toBe(distance);expect(edit).not.toHaveProperty("both_sides");
  });
  it("routes inline Corner=Round through Rhino dispatch, native hover and the same side-pick execute",async()=>{
    const f=fixture([hit("polyline")]);
    await startInline(f,"_Offset _Distance = 1m _Corner = Round");
    expect(f.mode()?.options).toMatchObject({Corner:"Round",Distance:"1000 mm",ThroughPoint:"No"});
    const capture=f.mode()!.exactCurveConstruction!;
    capture.hover!([3,5,8]);await tick();
    const [lease,cmd]=f.peek.mock.lastCall!;
    // startInline uses WORLD_TOP_CPLANE, so the XY side pick is [3,5].
    expect(cmd.edits[0]).toMatchObject({curve:"polyline",distance:1,corner:"round",pick:[3,5]});
    expect(capture.preview([3,5,8])).toBeNull();
    expect(f.execute).not.toHaveBeenCalled();
    capture.point([3,5,8]);await tick();
    expect(f.execute.mock.calls).toEqual([[lease,cmd]]);
  });
  it("uses the same live Corner chip text route, retaining distance and source on correction",async()=>{
    const f=fixture([hit("polyline")]);
    await startInline(f,"Offset Distance=1m");
    expect(f.mode()?.options.Corner).toBe("Sharp");
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await f.tool.settled();
    f.mode()!.exactCurveConstruction!.text("Corner",[3,5,8]);await tick();
    expect(f.mode()?.options.Corner).toBe("Round");
    expect(f.peek.mock.lastCall?.[1].edits[0]).toMatchObject({corner:"round",distance:1});
    const current=f.mode();
    f.mode()!.exactCurveConstruction!.text("Corner=typo");
    expect(f.mode()).toBe(current);
    f.mode()!.exactCurveConstruction!.text("Corner=Sharp",[3,5,8]);await tick();
    expect(f.mode()?.options.Corner).toBe("Sharp");
    expect(f.peek.mock.lastCall?.[1].edits[0]).not.toHaveProperty("corner");
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("does not silently drop an explicit BothSides request in inline ThroughPoint mode",async()=>{
    const port=adapter(),f=fixture([loose],port);
    await startInline(f,"Offset ThroughPoint BothSides=Yes");
    expect(f.mode()?.options).toMatchObject({BothSides:"Yes",ThroughPoint:"Yes"});
    pick(f);await tick();
    expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("BothSides with ThroughPoint"));
    expect(port.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  });
  it("doesn't expose a missing renderer and does not silently commit single on an explicit Yes",async()=>{
    const f=fixture([loose]);f.tool.start("Offset","Distance = 2m","m",frame);
    expect(f.mode()?.options).not.toHaveProperty("BothSides");
    expect(f.tool.text("BothSides = Yes")).toBe(true);pick(f);await tick();
    expect(f.execute).not.toHaveBeenCalled();expect(f.peek).not.toHaveBeenCalled();expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("unavailable"));
  });
  it.each(["unknown","unsupported"] as const)("refuses %s rather than dropping the source metadata or falling back to single",async status=>{
    const port=adapter(),f=fixture([{...loose,offsetSource:()=>status}],port);
    f.tool.start("Offset","BothSides=Yes","m",frame);f.tool.text("Distance=2m");
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);pick(f);await tick();
    expect(port.peek).not.toHaveBeenCalled();expect(f.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  });
  it("never renders a geometry-only lease for a bound source",async()=>{
    const port=adapter(),f=fixture([{...loose,offsetSource:()=>"bound"}],port);
    f.tool.start("Offset","BothSides=Yes","m",frame);f.tool.text("Distance=2m");pick(f);await tick();
    expect(port.peek).toHaveBeenCalledOnce();expect(port.show).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
    expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("binding"));
  });
  it("queues one early click and commits only after both outputs of that exact lease are drawn",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    f.mode()!.exactCurveConstruction!.hover!([3,5,7]);await tick();
    expect(f.mode()!.exactCurveConstruction!.preview([3,5,7])).toBeNull(); // pair uses only its two native outputs
    const [old,oldPaint]=port.show.mock.calls[0],ids=["fresh1:1","fresh1:2"];
    pick(f);await tick();const [actual,paint]=port.show.mock.calls[1];
    expect(old.cancel).toHaveBeenCalledOnce();expect(old.commit).not.toHaveBeenCalled();
    oldPaint(ids,old.projection);paint(ids,{...actual.projection});paint(ids.slice(0,1),actual.projection);paint([ids[0],ids[0]],actual.projection);
    await tick();expect(actual.mark).not.toHaveBeenCalled();expect(actual.commit).not.toHaveBeenCalled();
    f.mode()!.exactCurveConstruction!.hover!([3,2,1]); // hovering cannot replace the user's pending click
    paint([...ids].reverse(),actual.projection);await tick();
    expect(port.peek).toHaveBeenCalledTimes(2);expect(actual.mark).toHaveBeenCalledOnce();expect(actual.commit).toHaveBeenCalledOnce();
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("replaces a native NURBS pair at a stationary cursor and commits only the new width",async()=>{
    const port=adapter(),f=fixture([loose],port);
    port.peek.mockImplementation(async(_l,c)=>{
      const g=staged(c,port.peek.mock.calls.length);
      return {...g,projection:{...g.projection,curveCaches:g.projection.curveCaches.map(cache=>({
        ...cache,representation:"nurbs_polyline" as const,positions:[[0,0,0],[4,0,0],[4,2,0]] as const,
      }))}};
    });
    f.tool.start("Offset","Distance=1m BothSides=Yes","m",frame);
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await f.tool.settled();
    const [old,oldDraw]=port.show.mock.calls[0],ids=["fresh1:1","fresh1:2"];
    oldDraw(ids,old.projection);
    f.tool.text("Distance=500mm");await f.tool.settled();
    const [fresh,draw]=port.show.mock.calls[1];
    expect(port.peek).toHaveBeenCalledTimes(2);
    expect(port.peek.mock.lastCall?.[1].edits[0]).toMatchObject({curve:"rail",distance:.5,both_sides:true,pick:[1,3]});
    expect(old.cancel).toHaveBeenCalledOnce();
    pick(f);await f.tool.settled();
    oldDraw(ids,old.projection);await f.tool.settled();
    expect(old.commit).not.toHaveBeenCalled();
    expect(fresh.commit).not.toHaveBeenCalled();
    draw(ids,fresh.projection);await f.tool.settled();
    expect(fresh.commit).toHaveBeenCalledOnce();expect(f.execute).not.toHaveBeenCalled();
  });
  it.each(["queued","leased"] as const)("does not renew a revoked pair input during a stationary refresh (%s)",async state=>{
    const port=adapter(),selection=createExactInteractionRefV2("A");
    port.capture.mockImplementation(()=>captureExactPreviewAuthorityV2(()=>({selectionVersion:selection.version,planeVersion:0})));
    const f=fixture([loose],port);
    f.tool.start("Offset","Distance=1m BothSides=Yes","m",frame);
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);
    if(state==="leased")await f.tool.settled();
    const presented=port.show.mock.calls[0];
    selection.current="B";selection.current="A";
    f.tool.text("Distance=500mm");await f.tool.settled();
    expect(port.peek).toHaveBeenCalledTimes(state==="leased"?1:0);
    if(presented){
      const [g,draw]=presented;draw(["fresh1:1","fresh1:2"],g.projection);await f.tool.settled();
      expect(g.cancel).toHaveBeenCalledOnce();expect(g.commit).not.toHaveBeenCalled();
    }
    expect(f.tool.active()).toBe(false);
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("recovers a fixed pair under the last hover after rejecting ThroughPoint plus BothSides",async()=>{
    const port=adapter(),f=fixture([loose],port);
    f.tool.start("Offset","Distance=1m BothSides=Yes","m",frame);
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await f.tool.settled();
    const [old]=port.show.mock.calls[0];
    f.tool.text("ThroughPoint=Yes");await f.tool.settled();
    expect(old.cancel).toHaveBeenCalledOnce();
    expect(port.peek).toHaveBeenCalledOnce();
    expect(f.mode()?.options).toMatchObject({BothSides:"Yes",ThroughPoint:"Yes"});
    f.tool.text("Distance=500mm");await f.tool.settled();
    expect(port.peek).toHaveBeenCalledTimes(2);
    expect(port.peek.mock.lastCall?.[1].edits[0]).toMatchObject({distance:.5,both_sides:true,pick:[1,3]});
    expect(f.execute).not.toHaveBeenCalled();
  });
  it.each(["commit","cancel","revoke","invalid ray"] as const)("keeps the original grant across single-to-pair paint handoff (%s)",async action=>{
    const callbacks:FrameRequestCallback[]=[];
    vi.stubGlobal("requestAnimationFrame",(cb:FrameRequestCallback)=>callbacks.push(cb));
    try{
      const port=adapter(),plane=createExactInteractionRefV2("Top");
      let oldGhost=false;
      port.capture.mockImplementation(()=>{
        const current=captureExactPreviewAuthorityV2(()=>({selectionVersion:0,planeVersion:plane.version}));
        return ()=>current()&&!oldGhost;
      });
      const f=fixture([loose],port);
      f.tool.start("Offset","Distance=1m","m",frame);
      f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await f.tool.settled();
      oldGhost=true; // React still has the caller's previous single presentation.
      f.tool.text("BothSides=Yes");
      f.tool.text("Distance=500mm");
      expect(callbacks.length).toBeGreaterThan(0);
      if(action==="invalid ray")f.mode()!.exactCurveConstruction!.hoverInvalid!();
      else pick(f); // early click before the old overlay is removed
      expect(port.peek).not.toHaveBeenCalled();
      if(action==="cancel")f.mode()!.exactDocumentCancel!();
      if(action==="revoke"){plane.current="Front";plane.current="Top";}
      oldGhost=false;for(const cb of callbacks)cb(0);await f.tool.settled();
      if(action!=="commit"){
        expect(port.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
        if(action==="invalid ray")expect(f.tool.active()).toBe(true);
        return;
      }
      expect(port.peek).toHaveBeenCalledOnce();
      expect(port.peek.mock.lastCall?.[1].edits[0]).toMatchObject({distance:.5,both_sides:true,pick:[1,3]});
      const [g,draw]=port.show.mock.calls[0];
      expect(g.commit).not.toHaveBeenCalled();
      draw(["fresh1:1","fresh1:2"],g.projection);await f.tool.settled();
      expect(g.commit).toHaveBeenCalledOnce();expect(f.execute).not.toHaveBeenCalled();
    }finally{vi.unstubAllGlobals();}
  });
  it("changes between a single and paired Offset at the last pick without a second hover",async()=>{
    const port=adapter(),f=fixture([loose],port);
    f.tool.start("Offset","Distance=1m","m",frame);
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await f.tool.settled();
    expect(f.peek.mock.lastCall?.[1].edits[0]).toMatchObject({distance:1,pick:[1,3]});
    f.tool.text("BothSides=Yes");await f.tool.settled();
    expect(port.peek.mock.lastCall?.[1].edits[0]).toMatchObject({distance:1,pick:[1,3],both_sides:true});
    const [g]=port.show.mock.calls[0];
    f.tool.text("BothSides=No");await f.tool.settled();
    expect(g.cancel).toHaveBeenCalledOnce();
    expect(f.peek).toHaveBeenCalledTimes(2);
    expect(f.peek.mock.lastCall?.[1].edits[0].both_sides).toBeUndefined();
    expect(g.commit).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  });
  it("retires the unconfirmed Offset pair when the viewport loses the ray without reviving it from command text",async()=>{
    const port=adapter(),f=fixture([loose],port);
    f.tool.start("Offset","Distance=1m BothSides=Yes","m",frame);
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await f.tool.settled();
    const [old,oldDraw]=port.show.mock.calls[0];
    f.mode()!.exactCurveConstruction!.hoverInvalid?.();
    f.mode()!.exactCurveConstruction!.text("Distance=500mm",[3,5,8]);await f.tool.settled();
    expect(old.cancel).toHaveBeenCalledOnce();
    expect(port.peek).toHaveBeenCalledTimes(1);
    oldDraw(["fresh1:1","fresh1:2"],old.projection);
    f.mode()!.exactCurveConstruction!.hover!([3,6,8]);await f.tool.settled();
    expect(port.peek.mock.lastCall?.[1].edits[0]).toMatchObject({pick:[2,3],distance:.5,both_sides:true});
    expect(old.commit).not.toHaveBeenCalled();
    const [fresh,draw]=port.show.mock.calls[1];
    f.mode()!.exactCurveConstruction!.point([3,6,8]);
    f.mode()!.exactCurveConstruction!.hoverInvalid!();
    draw(["fresh1:1","fresh1:2"],fresh.projection);await f.tool.settled();
    expect(fresh.commit).toHaveBeenCalledOnce();
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("retires a drawn BothSides Offset lease through the interactive-session cancel route",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m BothSides=Yes","m",frame);
    const input=f.mode()!;
    input.exactCurveConstruction!.hover!([3,5,7]);await f.tool.settled();
    const [g,ack]=port.show.mock.calls[0];ack(["fresh1:1","fresh1:2"],g.projection);
    input.exactDocumentCancel!();await f.tool.settled();
    expect(g.cancel).toHaveBeenCalledOnce();expect(g.commit).not.toHaveBeenCalled();
    expect(f.mode()).toBeNull();expect(f.tool.active()).toBe(false);
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("keeps the selected source and drawn native lease after a mistyped BothSides option",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    const mode=f.mode()!,input=mode.exactCurveConstruction!;
    input.hover!([3,5,8]);await tick();const [g,drawn]=port.show.mock.calls[0];
    drawn(["fresh1:1","fresh1:2"],g.projection);
    input.text("BothSides=Yse");
    expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("BothSides=Yes or No"));
    expect(f.mode()).toBe(mode);
    expect(mode.selectedTargetIds).toEqual(["rail"]);
    expect(mode.options).toMatchObject({Distance:"2 m",BothSides:"Yes"});
    await tick();
    expect(g.cancel).not.toHaveBeenCalled();expect(g.commit).not.toHaveBeenCalled();
    pick(f);await tick();
    expect(g.commit).toHaveBeenCalledOnce();expect(port.peek).toHaveBeenCalledOnce();
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("accepts a corrected BothSides setting without reselecting the curve",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);
    expect(f.tool.text("BothSides=Np")).toBe(true);
    expect(f.tool.text("BothSides=Yes")).toBe(true);
    expect(f.mode()?.selectedTargetIds).toEqual(["rail"]);
    expect(f.mode()?.options).toMatchObject({Distance:"2 m",BothSides:"Yes"});
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await tick();
    expect(port.peek).toHaveBeenCalledOnce();
    expect(port.peek.mock.calls[0][1].edits[0]).toMatchObject({curve:"rail",distance:2,both_sides:true});
    expect(f.execute).not.toHaveBeenCalled();
  });
  it.each(["same","opposite"] as const)("confirms an already drawn symmetric pair on the first nonzero click (%s)",async(side)=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await tick();const [g,ack]=port.show.mock.calls[0];
    ack(["fresh1:1","fresh1:2"],g.projection);
    await tick();expect(g.commit).not.toHaveBeenCalled(); // preview draws by themselves do not commit
    vi.mocked(g.side!).mockResolvedValue(side);
    f.mode()!.exactCurveConstruction!.point([3,5.0000000000002,8.0000000000002]);await tick();
    expect(g.side).toHaveBeenCalledOnce();expect(g.commit).toHaveBeenCalledOnce();expect(port.peek).toHaveBeenCalledOnce();
  });
  it.each(["zero","unknown"] as const)("does not write or keep a confirmed grant for a %s native side",async answer=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);await tick();const [g,ack]=port.show.mock.calls[0];ack(["fresh1:1","fresh1:2"],g.projection);
    vi.mocked(g.side!).mockResolvedValue(answer);pick(f);await tick();
    expect(g.commit).not.toHaveBeenCalled();expect(g.cancel).toHaveBeenCalledOnce();expect(f.execute).not.toHaveBeenCalled();
  });
  it("rejects a late same-side verdict after Escape",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    pick(f);await tick();const [g,ack]=port.show.mock.calls[0];ack(["fresh1:1","fresh1:2"],g.projection);
    let release!:()=>void;vi.mocked(g.side!).mockImplementation(()=>new Promise(r=>{release=()=>r("same");}));
    pick(f);await tick();f.tool.cancel();release();await tick();expect(g.commit).not.toHaveBeenCalled();expect(g.cancel).toHaveBeenCalledOnce();
  });
  it.each(["selection","plane"] as const)("rejects queued input after %s changes and restores the same value",async which=>{
    const port=adapter(),selection=createExactInteractionRefV2("A"),plane=createExactInteractionRefV2("Top");
    const changed=which==="selection"?selection:plane;
    port.capture.mockImplementation(()=>captureExactPreviewAuthorityV2(()=>({selectionVersion:selection.version,planeVersion:plane.version})));
    const f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    pick(f);const initial=changed.current;changed.current="Other";changed.current=initial;await tick();
    expect(port.peek).not.toHaveBeenCalled();expect(port.show).not.toHaveBeenCalled();
    pick(f);await tick();expect(f.tool.active()).toBe(false);expect(f.execute).not.toHaveBeenCalled();
  });
  it("does not commit when the prior rendered input is no longer current, including Escape",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    pick(f);await tick();const [g,drawn]=port.show.mock.calls[0];
    drawn(["fresh1:1","fresh1:2"],g.projection);pick(f);f.tool.cancel();await tick();
    expect(g.commit).not.toHaveBeenCalled();expect(g.cancel).toHaveBeenCalledOnce();expect(f.execute).not.toHaveBeenCalled();
  });
  it("requires the same captured authority when a confirmed commit leaves the ordered queue",async()=>{
    const port=adapter(),v=createExactInteractionRefV2("Top");
    port.capture.mockImplementation(()=>captureExactPreviewAuthorityV2(()=>({selectionVersion:0,planeVersion:v.version})));
    const f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    pick(f);await tick();const [g,drawn]=port.show.mock.calls[0];drawn(["fresh1:1","fresh1:2"],g.projection);
    pick(f);v.current="Front";v.current="Top";await tick();expect(g.commit).not.toHaveBeenCalled();expect(g.cancel).toHaveBeenCalledOnce();
  });
  it("sends no preview or edit if the host cannot capture this input",async()=>{
    const port=adapter();port.capture.mockReturnValue(()=>false);const f=fixture([loose],port);
    f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");pick(f);await tick();
    expect(port.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();expect(f.tool.active()).toBe(false);
  });
  it("rejects ThroughPoint+Yes; explicit No restores the existing native single ThroughPoint command",async()=>{
    const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","BothSides = Yes","m",frame);f.tool.text("ThroughPoint");
    pick(f);await tick();expect(port.peek).not.toHaveBeenCalled();expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("not supported"));
    f.tool.text("BothSides=No");pick(f);await tick();
    const ed=(f.execute.mock.calls[0][1] as OffsetEdit).edits[0];expect(ed.distance).toBe(null);expect(ed).not.toHaveProperty("both_sides");
  });
  it("cancels a late native read when Yes changes to No, and never paints the retired pair",async()=>{
    const port=adapter();let resume!:()=>void,superseded!:OffsetPairGhostV2;
    port.peek.mockImplementationOnce(async(_l,c)=>{superseded=staged(c);await new Promise<void>(r=>{resume=r;});return superseded;});
    const f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");
    f.mode()!.exactCurveConstruction!.hover!([3,5,7]);await tick();f.tool.text("BothSides=No");
    f.mode()!.exactCurveConstruction!.hover!([3,5,8]);resume();await tick();
    expect(superseded.cancel).toHaveBeenCalledTimes(1);expect(port.show).not.toHaveBeenCalled();expect(f.peek).toHaveBeenCalledTimes(1);expect(f.execute).not.toHaveBeenCalled();
  });
  it("cancels an already presented lease when the live pick or workplane changes before paint",async()=>{
    let live=true;const port=adapter(),f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame,()=>live);
    f.tool.text("BothSides=Yes");pick(f);await tick();const [g,ack]=port.show.mock.calls[0];live=false;ack(["fresh1:1","fresh1:2"],g.projection);await tick();
    expect(g.cancel).toHaveBeenCalledTimes(1);expect(g.commit).not.toHaveBeenCalled();expect(f.tool.active()).toBe(false);
  });
  it("cancels partial native results; clicking cannot execute a single offset",async()=>{
    const port=adapter();let partial!:OffsetPairGhostV2;
    port.peek.mockImplementation(async(_l,c)=>{const g=staged(c);return partial={...g,projection:{...g.projection,curveCaches:g.projection.curveCaches.slice(0,1)}};});
    const f=fixture([loose],port);f.tool.start("Offset","Distance=2m","m",frame);f.tool.text("BothSides=Yes");pick(f);await tick();
    expect(partial.cancel).toHaveBeenCalledTimes(1);expect(port.show).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  });
});

it("Trim previews native survivors of the hovered physical solid-free curve, then applies only clicked intervals",async()=>{
  const lease={documentId:"d",revision:4};
  const survivor={entityId:"fresh1:0:1",representation:"line" as const,placement:frame,positions:[[0,0,0],[2,0,0]] as const};
  const ghost={lease,bodies:[],curves:[survivor],points:[]};
  const peek=vi.fn(async()=>ghost), paint=vi.fn();
  const f=fixture([],undefined,{peek,paint});
  f.tool.start("Trim","","m",frame);
  const knife=hit("knife"),target=hit("cut-me");
  f.tool.pick(knife);
  f.tool.hoverPicked(target,v(3,6,7));expect(peek).not.toHaveBeenCalled();
  await f.tool.finish();
  f.tool.hoverPicked(knife,v(3,6,7));expect(peek).not.toHaveBeenCalled();
  f.tool.hoverPicked(target,v(3,6,7));await f.tool.settled();
  const edit={operation:"trim_picked",curve:"cut-me",cutters:["knife"],chart:frame,pick:[2,2],output_prefix:"fresh1:0"};
  expect(peek).toHaveBeenLastCalledWith(lease,{type:"curve_edit",edits:[edit]},[]);
  expect(paint).toHaveBeenLastCalledWith(ghost);expect(f.execute).not.toHaveBeenCalled();
  f.tool.pick(target,v(3,6,7));await f.tool.settled();
  f.tool.hoverPicked(target,v(3,2,1));await f.tool.settled();
  expect(peek).toHaveBeenLastCalledWith(lease,{type:"curve_edit",edits:[{...edit,additional_picks:[[-2,-4]]}]},[]);
  f.tool.hoverPicked();await f.tool.settled();
  expect(peek).toHaveBeenLastCalledWith(lease,{type:"curve_edit",edits:[edit]},[]);
  await f.tool.finish();
  expect(f.execute.mock.calls).toEqual([[lease,{type:"curve_edit",edits:[edit]}]]);
  expect(paint).toHaveBeenLastCalledWith(undefined);
});

it("keeps Trim's cutters and queue after a native refusal and undoes the most recent physical pick",async()=>{
  const lease={documentId:"d",revision:4};
  const ghost={lease,bodies:[],curves:[],points:[]};
  const peek=vi.fn(async()=>ghost),paint=vi.fn();
  const f=fixture([hit("knife")],undefined,{peek,paint});
  f.execute.mockResolvedValueOnce({kind:"rejected",code:"geometryRejected",message:"ambiguous pick at split node"});
  expect(f.tool.start("Trim","","m",frame)).toBe(true);
  f.tool.pick(hit("a"),v(3,6,7));
  f.tool.pick(hit("b"),v(3,3,2));
  f.tool.pick(hit("a"),v(3,1,5));
  await f.tool.finish();
  expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.report).toHaveBeenLastCalledWith("error",expect.stringContaining("ambiguous pick at split node"));
  expect(f.tool.hoverPicking()).toBe(true);
  expect(f.tool.text("_Undo")).toBe(true);
  await f.tool.settled();
  expect(f.execute).toHaveBeenCalledTimes(1);
  const edit=(curve:string,i:number,pick:[number,number])=>({operation:"trim_picked",curve,
    cutters:["knife"],chart:frame,pick,output_prefix:"fresh1:"+i});
  const a=edit("a",0,[2,2]),b=edit("b",1,[-1,-3]);
  const corrected={type:"curve_edit",edits:[a,b]};
  expect(peek).toHaveBeenLastCalledWith(lease,corrected,[]);
  await f.tool.finish();
  expect(f.execute).toHaveBeenCalledTimes(2);
  expect(f.execute).toHaveBeenLastCalledWith(lease,corrected);
  expect(f.tool.active()).toBe(false);
});

it("consumes U as Trim draft undo even when it leaves no applied picks",async()=>{
  const f=fixture([hit("knife")]);
  f.tool.start("Trim","","m",frame);
  f.tool.pick(hit("a"),v(3,6,7));
  f.tool.pick(hit("b"),v(3,3,2));
  expect(f.tool.text("U")).toBe(true);
  expect(f.tool.text("undo")).toBe(true);
  expect(f.tool.text("U")).toBe(true);
  await f.tool.finish();
  expect(f.tool.hoverPicking()).toBe(true);
  expect(f.execute).not.toHaveBeenCalled();
});

it("Trim accepts a zero-upsert preview and escape retires the pending native query",async()=>{
  const lease={documentId:"d",revision:4};
  const gone={lease,bodies:[],curves:[],points:[],trimSources:["a"]};
  const paint=vi.fn();
  let release!:()=>void;
  const peek=vi.fn(async()=>gone);
  const f=fixture([hit("knife")],undefined,{peek,paint});
  f.tool.start("Trim","","m",frame);
  f.tool.pick(hit("a"),v(3,1,2));await f.tool.settled();
  expect(paint).toHaveBeenLastCalledWith(gone);
  await f.tool.finish();expect(f.execute).toHaveBeenCalledTimes(1);
  peek.mockImplementationOnce(()=>new Promise(resolve=>{release=()=>resolve(gone);}));
  f.tool.start("Trim","","m",frame);f.tool.hoverPicked(hit("a"),v(3,1,2));await tick();
  f.tool.cancel();release();await f.tool.settled();
  expect(paint).toHaveBeenLastCalledWith(undefined);
  expect(f.execute).toHaveBeenCalledTimes(1);
});

it("zero-upsert Trim asks the real authoring controller to read a removed target and retires the staged receipt",async()=>{
  const requests=vi.fn();
  let published:ExactAuthoringLeaseV2|undefined;
  let removed=["a"];
  const controller=createExactAuthoringV2({
    documentId:"trim-native",chordTolerance:.001,
    client:{async send(input){
      const r=JSON.parse(input);requests(r);
      const output=(result:unknown)=>({kind:"reply" as const,output:JSON.stringify({ok:true,protocolVersion:2,documentId:"trim-native",revision:0,result})});
      if(r.op==="open")return output({op:"open"});
      if(r.op==="read")return output({op:"read",undoDepth:1,redoDepth:0,views:[]});
      if(r.command.type==="preview")return output({op:"execute",reply:{base_revision:0,revision:0,output:{
        kind:"preview",change:{upserted:[],removed},lease:{owner:r.command.owner,session:"preview",generation:1,base_revision:0},
      }}});
      if(r.command.type==="cancel_preview")return output({op:"execute",reply:{base_revision:0,revision:0,output:{kind:"preview_cancelled"}}});
      throw Error("unexpected wire write");
    }},
    project:projectKernelReadReplyV2,publish:(_p,lease)=>{published=lease;return true;},
    leaseOwner:{current:()=>published,holdAuthoring:()=>true,releaseAuthoring:()=>{}},
  });
  await controller.open();
  const cmd={type:"curve_edit",edits:[{operation:"trim_picked",curve:"a",cutters:["knife"],chart:frame,
    pick:[1,0],additional_picks:[[4,0],[7,0]],output_prefix:"preview:a"}]};
  const result=await controller.peekM2(published!,cmd);
  expect(result).toMatchObject({kind:"projection",projection:{revision:0}});
  if(result.kind!=="projection")throw Error("expected native deletion projection");
  expect(result.projection.curveCaches??[]).toEqual([]);
  expect(requests.mock.calls.slice(2).map(c=>c[0])).toMatchObject([
    {op:"execute",command:{type:"preview",edit:cmd}},
    {op:"read",entityId:"a",previewLease:{generation:1}},
    {op:"execute",command:{type:"cancel_preview"}},
  ]);
  expect(requests.mock.calls[3][0]).not.toHaveProperty("entityIds");
  expect(controller.canSave()).toBe(true);
  removed=["knife"];
  expect(await controller.peekM2(published!,cmd)).toMatchObject({kind:"rejected",code:"invalidPreviewTarget"});
  expect(requests.mock.calls.slice(5).map(c=>c[0])).toMatchObject([
    {op:"execute",command:{type:"preview"}},{op:"execute",command:{type:"cancel_preview"}},
  ]);
});
