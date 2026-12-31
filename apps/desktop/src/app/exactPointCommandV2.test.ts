import {pathExactPointCommandsV2 as path} from "./pathExactPointCommandsV2";
import {expect,it,vi} from "vitest";
import type {CameraPreset,InteractiveSessionState} from "../types/blueprint";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {startExactPointCommandV2,type ExactPointDefinitionV2} from "./exactPointCommandV2";
import {rectanglePolygonExactPointCommandsV2 as shape} from "./rectanglePolygonExactPointCommandsV2";
import {conicExactPointCommandsV2 as conic} from "./conicExactPointCommandsV2";
import {standalonePointV2} from "./standalonePointV2";
import {createExactAppSessionV2} from "./exactAppSessionV2";
import {DocumentStore} from "./documentStore";
import {repeatCommand} from "./commands/dispatch/repeatCommand";

const start:ExactPointDefinitionV2["start"]=()=>({
  prompt:"First point?",points:[],
  step(first){
    if(first.kind!=="point")return {error:"Pick the first point."};
    return {prompt:"Second point?",points:[first.point],canFinish:true,
      preview:p=>({curves:[],markers:[],meshes:[],guideLines:[{from:first.point,to:p}]}),
      step(input){return input.kind==="text"&&input.cursor
        ?{command:{type:"example",first:first.point,second:input.cursor}}
        :input.kind==="point"?{command:{type:"example",first:first.point,second:input.point}}
        :{error:"Pick the second point."};},
    };
  },
});
function fixture(defer=false) {
  let mode:InteractiveSessionState|null=null;
  let current=true;
  const lease={documentId:"free",revision:defer?0:4};
  const execute=vi.fn().mockResolvedValue({kind:"published"});
  const owner={controller:{execute}};
  let active=defer?undefined:owner;
  let opened=()=>{};
  const pending=defer?new Promise<typeof owner>(resolve=>{opened=()=>{active=owner;resolve(owner);};}):Promise.resolve(owner);
  const operation={active:()=>active,current:()=>active?lease:undefined,ensure:()=>pending};
  const log=vi.fn();
  const setSession=(value:InteractiveSessionState|null)=>{mode=value;};
  startExactPointCommandV2({start},{
    context:{id:"fixture",plane:WORLD_TOP_CPLANE,units:"m"},raw:"",name:"Test",
    operation:operation as never,eligible:()=>true,current:()=>current,session:()=>mode,setSession,log,
  });
  return {execute,log,lease,mode:()=>mode!,cancel:()=>setSession(null),retire:()=>{current=false;},opened};
}
it("keeps hover and retired callbacks read-only, then executes once under the immutable lease",async()=>{
  const f=fixture(),first=f.mode().exactCurveConstruction!;
  first.point([1,2,0]);
  const second=f.mode().exactCurveConstruction!;
  expect(second.preview([6,7,0])?.guideLines).toEqual([{from:[1,2,0],to:[6,7,0]}]);
  first.point([9,9,9]);
  second.finish?.();
  expect(f.execute).not.toHaveBeenCalled();
  second.text("10m",[6,7,0]);
  second.point([8,8,0]);
  await Promise.resolve();
  expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.execute).toHaveBeenCalledWith(f.lease,{type:"example",first:[1,2,0],second:[6,7,0]});
  expect(f.mode()).toBeNull();
});
it("retires pending activation upon Escape or document replacement",async()=>{
  for(const key of ["cancel","retire"] as const){
    const f=fixture(true);
    f.mode().exactCurveConstruction!.point([1,2,0]);
    f.mode().exactCurveConstruction!.point([4,7,0]);
    f[key]();
    f.opened();
    await Promise.resolve();
    expect(f.execute).not.toHaveBeenCalled();
  }
});

it("invalid hover removes only the cursor-dependent preview, preserving accepted points and command identity",()=>{
  const f=fixture();f.mode().exactCurveConstruction!.point([1,2,0]);
  const mode=f.mode(),capture=mode.exactCurveConstruction!;
  expect(capture.preview([4,5,0])?.guideLines).toHaveLength(1);
  capture.hoverInvalid?.();
  expect(f.mode()).toBe(mode);
  expect(capture.preview([4,5,0])).toEqual({curves:[],meshes:[],markers:[[1,2,0]],guideLines:[]});
  capture.hover?.([6,7,0]);
  expect(capture.preview([6,7,0])?.guideLines).toHaveLength(1);
  expect(f.execute).not.toHaveBeenCalled();
});


function capture(definition:ExactPointDefinitionV2,name:string,raw:string,operation:ReturnType<typeof createExactAppSessionV2>){
  let mode:InteractiveSessionState|null=null, pane:CameraPreset="top";
  const log=vi.fn();
  startExactPointCommandV2(definition,{name,raw,context:{id:"fixture",plane:WORLD_TOP_CPLANE,units:"m"},
    operation,eligible:()=>true,current:()=>true,session:()=>mode,setSession:next=>{mode=next;},readPane:()=>pane,log});
  const session=()=>mode!;
  const interactive=()=>session().exactCurveConstruction!;
  const finish=()=>repeatCommand({interactive:session,finishInteractive:()=>interactive().finish!(),finishFeature:()=>false,
    creasePending:()=>false,finishSubd:()=>false,promptOpen:()=>false,pendingCommand:()=>null,last:()=>null,
    markRepeating:()=>{},issue:async()=>{},log});
  return {session,interactive,log,finish,pick(p:[number,number,number],preset:CameraPreset=pane){
    pane=preset;interactive().point(p,{session:session(),pane,generation:0});
  }};
}

it("preserves Polygon live Flip and NumSides past point Undo and a different viewport",async()=>{
  const lease={documentId:"doc",revision:2},execute=vi.fn().mockResolvedValue({kind:"published"});
  const owner={controller:{execute}};
  const command=capture(shape.Polygon,"Polygon","_Edge _NumSides=6",{current:()=>lease,active:()=>owner} as never);
  command.pick([0,0,0]);
  command.interactive().text("Flip=Yes");
  command.interactive().text("NumSides=5");
  command.interactive().text("Undo");
  expect(command.session().pickedPoints).toEqual([]);
  command.pick([2,4,1],"front");
  expect(command.session().options).toMatchObject({NumSides:"5",Flip:"Yes"});
  expect(command.session().centerArcPlane).toMatchObject({origin:[2,4,1],yAxis:[0,0,1]});
  command.pick([5,4,1],"front");
  await Promise.resolve();
  expect(execute).toHaveBeenCalledTimes(1);
  const committed=execute.mock.calls[0]![1];
  expect(committed).toMatchObject({type:"polyline",closed:true});
  expect(committed.points).toHaveLength(5);
  expect(committed.points.slice(0,2)).toEqual([{x:2,y:4,z:1},{x:5,y:4,z:1}]);
  for(const p of committed.points.slice(2)){expect(p.y).toBe(4);expect(p.z).toBeLessThan(1);}
});

it("keeps Arc's live direction after undoing the center and repicking in Front",async()=>{
  const lease={documentId:"doc",revision:2},execute=vi.fn().mockResolvedValue({kind:"published"});
  const owner={controller:{execute}},command=capture(conic.Arc,"Arc","",{current:()=>lease,active:()=>owner} as never);
  command.pick([0,0,0]);
  command.interactive().text("Direction=CW");
  command.interactive().text("U");
  expect(command.session().pickedPoints).toEqual([]);
  command.pick([2,4,1],"front");
  expect(command.session().options.Direction).toBe("CW");
  expect(command.session().centerArcPlane).toMatchObject({origin:[2,4,1],yAxis:[0,0,1]});
  command.pick([5,4,1],"front");
  expect(execute).not.toHaveBeenCalled();
  command.interactive().text("90");
  await vi.waitFor(()=>expect(command.session()).toBeNull());
  expect(execute).toHaveBeenCalledTimes(1);
  expect(execute.mock.calls[0]![1]).toMatchObject({type:"arc",radius:3,
    placement:{origin:{x:2,y:4,z:1},normal:{y:1},y_axis:{x:0,y:0,z:-1}},angles:{min:0,max:Math.PI/2}});
});

it("keeps Circle's diameter entry mode after center Undo and a new workplane",async()=>{
  const lease={documentId:"doc",revision:2},execute=vi.fn().mockResolvedValue({kind:"published"});
  const owner={controller:{execute}},command=capture(conic.Circle,"Circle","",{current:()=>lease,active:()=>owner} as never);
  command.pick([0,0,0]);
  command.interactive().text("Diameter=Yes");
  command.interactive().text("Undo");
  command.pick([2,4,1],"front");
  expect(command.session().options.Diameter).toBe("Yes");
  command.interactive().text("4m");
  await vi.waitFor(()=>expect(command.session()).toBeNull());
  expect(execute).toHaveBeenCalledTimes(1);
  expect(execute.mock.calls[0]![1]).toMatchObject({type:"circle",radius:2,
    placement:{origin:{x:2,y:4,z:1},normal:{x:0,y:-1,z:0}}});
});

it("empty Enter exits point picking without opening the kernel, but accepts Polygon's default sides",()=>{
  const ensure=vi.fn(),operation={current:()=>undefined,active:()=>undefined,ensure} as never;
  const point=capture(standalonePointV2,"Point","",operation);
  expect(point.session().canFinishWithEnter).toBe(true);
  point.finish();
  expect(point.session()).toBeNull();
  const polygon=capture(shape.Polygon,"Polygon","",operation);
  polygon.finish();
  expect(polygon.session().options.NumSides).toBe("6");
  expect(polygon.session().prompt).toContain("Center point");
  expect(ensure).not.toHaveBeenCalled();
});

it.each(["warmup","open"] as const)("cold final point: recovers only the pre-request warmup failure, not deployed %s requests",async fail=>{
  const calls:string[][]=[],store=new DocumentStore("m");
  const operation=createExactAppSessionV2(store,false,()=>{
    const first=!calls.length, client:string[]=[];
    calls.push(client);let revision=0;
    return {
      dispose(){client.push("dispose");},
      async warmup(){client.push("warmup");if(first&&fail==="warmup")throw Error("transient startup");},
      async send(input){
        const {op,documentId}=JSON.parse(input);client.push(op);
        if(op==="open"&&fail==="open")return {kind:"transportError",code:"kernelUnavailable",uncertain:true};
        const base_revision=revision;
        if(op==="execute")revision++;
        const result=op==="read"?{op,undoDepth:revision,redoDepth:0,views:[]}:
          op==="execute"?{op,reply:{revision,base_revision}}:{op};
        return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId,revision,result})};
      },
    };
  },()=>"doc");
  const command=capture(shape.Rectangle,"Rectangle","",operation);
  command.pick([1,2,0]);command.pick([3,4,0]);
  if(fail==="warmup"){
    await vi.waitFor(()=>expect(command.session()).toBeNull());
    expect(calls).toEqual([["warmup","dispose"],["warmup","open","read","execute","read"]]);
    expect(operation.current()?.revision).toBe(1);
  }else{
    await vi.waitFor(()=>expect(command.log).toHaveBeenCalledWith("error",expect.stringContaining("cannot accept")));
    expect(calls).toEqual([["warmup","open"]]);
    expect(command.session().pickedPoints).toEqual([[1,2,0]]);
  }
});


it("starts accepted preview after mounting the draft, and revokes it on draft or lease change",()=>{
  let mode:InteractiveSessionState|null=null, revision=0;
  const seen:{installed:InteractiveSessionState|null;current:()=>boolean}[]=[];
  const repaint=vi.fn();
  const make=(points:[number,number,number][]):ReturnType<ExactPointDefinitionV2["start"]>=>({
    prompt:"Through-point",points,
    prepareAccepted(done,current){seen.push({installed:mode,current});if(current())done();},
    step(input){return input.kind==="point"?make([...points,input.point])!:{error:"Pick a point."};}
  });
  startExactPointCommandV2({start:()=>make([])}, {
    name:"InterpCrv",raw:"_PersistentClose",context:{id:"curve",plane:WORLD_TOP_CPLANE,units:"m"},
    operation:{current:()=>({documentId:"doc",revision})} as never,
    eligible:()=>true,current:()=>true,session:()=>mode,setSession:s=>{mode=s;},repaintPreview:repaint,log:vi.fn(),
  });
  const first=seen[0].installed!;
  expect(seen[0].installed).toBe(first);
  first.exactCurveConstruction!.point([1,2,3]);
  expect(seen[0].current()).toBe(false);
  expect(seen[1].installed).toBe(mode);
  expect(seen[1].current()).toBe(true);
  revision++;
  expect(seen[1].current()).toBe(false);
  expect(repaint).toHaveBeenCalledTimes(2);
});

it("Polyline automatically commits a snapped start once, with no repeated seam or residual draft",async()=>{
  const lease={documentId:"doc",revision:2},execute=vi.fn().mockResolvedValue({kind:"published"});
  const owner={controller:{execute}},command=capture(path.Polyline,"Polyline","",{current:()=>lease,active:()=>owner} as never);
  command.pick([0,0,0]); command.pick([4,0,0]);
  command.pick([0,0,0]); // only two distinct vertices: keep drawing
  expect(command.session().pickedPoints).toHaveLength(2);
  command.pick([4,3,0]); command.pick([4,0,0]); // an earlier non-start point is not Close
  expect(command.session().pickedPoints).toHaveLength(4);
  command.interactive().text("Undo");
  expect(command.session().pickedPoints).toHaveLength(3);
  const final=command.interactive();
  expect(final.preview([0,0,0])?.guideLines).toHaveLength(3);
  final.point([0,0,0]); final.point([0,0,0]);
  await Promise.resolve();
  expect(execute).toHaveBeenCalledTimes(1);
  expect(execute).toHaveBeenCalledWith(lease,{type:"polyline",id:"fixture",closed:true,
    points:[{x:0,y:0,z:0},{x:4,y:0,z:0},{x:4,y:3,z:0}]});
  expect(command.session()).toBeNull();
  expect(final.preview([4,4,0])).toBeNull();
});

it("Polyline Enter still commits an open curve",async()=>{
  const lease={documentId:"doc",revision:2},execute=vi.fn().mockResolvedValue({kind:"published"});
  const owner={controller:{execute}},operation={current:()=>lease,active:()=>owner} as never;
  const open=capture(path.Polyline,"Polyline","",operation);
  open.pick([1,1,0]);open.pick([3,2,0]);
  open.finish();
  await Promise.resolve();
  expect(execute).toHaveBeenCalledTimes(1);
  expect(execute).toHaveBeenCalledWith(lease,{type:"polyline",id:"fixture",closed:false,
    points:[{x:1,y:1,z:0},{x:3,y:2,z:0}]});
  expect(open.session()).toBeNull();
});
