import {describe,it,expect,vi} from "vitest";
import type {CurveData} from "../types/blueprint";
import {buildPackedCadWorkerIndex,type PackedCadRequest,type PackedCadReply} from "./packedCadWorkerCore";
import {PackedCadSnapLifecycle,type PackedCadSnapScope,type PackedCadGeometryInput} from "./packedCadSnapLifecycle";
import type {PackedSnapLease} from "./packedEndMidSnap";

const opts:PackedCadSnapScope={enabled:true,rhino:true,layout:"single",preset:"top",knownUnclipped:true,
  osnapEnabled:true,filterKinds:["End","Mid"]};
const lease=():PackedSnapLease=>({session:{},geometryRevision:1,visibility:{},visibilityRevision:1});
const lines:CurveData[]=Array.from({length:530},(_,i)=>({
  id:"line-"+i,kind:"Line",closed:false,points:[{x:i,y:1,z:0},{x:i+.3,y:1.1,z:0}],
}));
const tick=()=>Promise.resolve();
function setup() {
  let live=lease(), legacy:PackedSnapLease|null=null,clock=0;
  const request=vi.fn((request:PackedCadRequest,signal:AbortSignal)=>new Promise<PackedCadReply>(resolve=>{
    pending.push({request,signal,resolve});
  }));
  const pending:Array<{request:PackedCadRequest;signal:AbortSignal;resolve:(reply:PackedCadReply)=>void}>=[];
  const dispose=vi.fn();
  const controller=new PackedCadSnapLifecycle(()=>live,stamp=>legacy?.session===stamp.session&&
    legacy.geometryRevision===stamp.geometryRevision&&legacy.visibility===stamp.visibility&&
    legacy.visibilityRevision===stamp.visibilityRevision,{request,dispose},()=>clock,1000);
  const input=(over?:Partial<PackedCadGeometryInput>)=>({
    lease:live,curves:lines,hiddenIds:new Set<string>(),editableLinesOnly:true,...over,
  });
  const pack=()=>{
    for(let i=0;i<40;i++)if(controller.step(128,2).stage==="worker")return;
    throw Error("should dispatch worker once packing completes");
  };
  const resolve=async(i=0)=>{pending[i].resolve(buildPackedCadWorkerIndex(pending[i].request));await tick();};
  const validate=()=>{
    for(let i=0;i<150;i++)if(controller.step(2048,2).stage==="ready")return;
    throw Error("should validate packet");
  };
  return {controller,input,request,pending,dispose,pack,resolve,validate,setTime:(t:number)=>{clock=t;},
    setLegacy:(value:PackedSnapLease|null)=>{legacy=value;},
    update:(change:Partial<PackedSnapLease>)=>{live={...live,...change};}};
}
describe("opt-in CPU/Worker snap lifecycle",()=>{
  it.each<Partial<PackedCadSnapScope>>([
    {enabled:false},{rhino:false},{layout:"4view"},{preset:"perspective"},{knownUnclipped:false},
    {filterKinds:["End","Near"]},{filterKinds:["Point"]},{osnapEnabled:false},
  ])("unsupported/disabled scopes never launch a worker and leave their current legacy route (%j)",change=>{
    const s=setup(),scope={...opts,...change};
    expect(s.controller.start(scope,s.input())).toBe("legacy");
    expect(s.controller.route(scope).route).toBe("legacy");
    expect(s.request).not.toHaveBeenCalled();
  });
  it("blocks object clicks while pending, advertises typing and explicit off, not silent free-pick",async()=>{
    const s=setup();expect(s.controller.start(opts,s.input())).toBe("queued");
    expect(s.request).not.toHaveBeenCalled();
    expect(s.controller.route(opts)).toMatchObject({
      route:"blocked",status:"preparing",canTypeCoordinates:true,mayExplicitlyDisableObjectSnaps:true,
      message:{zh:expect.stringContaining("正在准备对象捕捉")},
    });
    expect(s.controller.route({...opts,osnapEnabled:false})).toEqual({route:"legacy",reason:"object-snaps-off"});
    expect(s.controller.route(opts).route).toBe("blocked");
    expect(s.controller.step(4,2)).toEqual({stage:"packing",worked:4});
    s.pack();
    expect(s.controller.step().stage).toBe("worker");
    await s.resolve();
    expect(s.controller.step(1,2).stage).toBe("validating");
    expect(s.controller.route(opts).route).toBe("blocked");
    s.validate();
    expect(s.controller.route(opts)).toMatchObject({route:"packed",refreshing:false});
  });
  it("keeps a same-lease ready packed or legacy source while refreshing, never a previous revision",async()=>{
    const s=setup();
    s.setLegacy(s.input().lease);
    s.controller.start(opts,s.input());
    expect(s.controller.route(opts)).toEqual({route:"legacy",reason:"matching-legacy-cache"});
    s.pack();await s.resolve();s.validate();
    const ready=s.controller.route(opts);
    expect(ready.route).toBe("packed");
    expect(s.controller.start(opts,s.input())).toBe("cached");
    expect(s.controller.start(opts,s.input(),true)).toBe("queued");
    expect(s.controller.route(opts)).toMatchObject({route:"packed",refreshing:true});
    if(ready.route==="packed")expect(s.controller.route(opts)).toMatchObject({receiver:ready.receiver});
    s.update({geometryRevision:2});
    expect(s.controller.route(opts)).toMatchObject({route:"blocked",requestMatchingLegacy:true});
  });
  it.each<Partial<PackedSnapLease>>([{session:{}},{geometryRevision:2},{visibility:{}},{visibilityRevision:2}])(
    "cancels the old job and ignores an unwanted late reply (%j)",async stamp=>{
      const s=setup();s.controller.start(opts,s.input());s.pack();
      const old=s.pending[0];
      s.update(stamp);
      expect(s.controller.route(opts)).toMatchObject({route:"blocked",requestMatchingLegacy:true});
      expect(old.signal.aborted).toBe(true);
      await s.resolve();
      expect(s.controller.route(opts).route).toBe("blocked");
      expect(s.controller.start(opts,s.input())).toBe("queued");
      s.pack();await s.resolve(1);s.validate();
      expect(s.controller.route(opts).route).toBe("packed");
    },
  );
  it("expired budget requests the exactly matching old route and keeps current ready data on a refresh timeout",async()=>{
    const s=setup();s.controller.start(opts,s.input());s.pack();s.setTime(1001);
    expect(s.controller.step()).toEqual({stage:"legacy",worked:0});
    expect(s.pending[0].signal.aborted).toBe(true);
    expect(s.controller.route(opts)).toMatchObject({route:"blocked",status:"waiting-exact-legacy"});
    s.setLegacy(s.input().lease);
    expect(s.controller.route(opts)).toEqual({route:"legacy",reason:"matching-legacy-cache"});
    expect(s.controller.start(opts,s.input(),true)).toBe("queued");
    s.pack();await s.resolve(1);s.validate();
    expect(s.controller.start(opts,s.input(),true)).toBe("queued");
    s.setTime(2002);expect(s.controller.step().stage).toBe("ready");
    expect(s.controller.route(opts)).toMatchObject({route:"packed",refreshing:false});
  });
  it("filters hidden lines before posting and sends no malformed or mixed scene",()=>{
    const s=setup(),hiddenIds=new Set([lines[0].id!,lines[3].id!]);
    s.controller.start(opts,s.input({hiddenIds}));s.pack();
    expect(s.pending[0].request.lineCount).toBe(528);
    expect([...s.pending[0].request.coords.slice(0,3)]).toEqual([1,1,0]);
    s.controller.close();expect(s.pending[0].signal.aborted).toBe(true);
    expect(s.dispose).toHaveBeenCalledOnce();
    expect(s.controller.start(opts,s.input({curves:[{...lines[0],kind:"Arc"},...lines.slice(1)]}))).toBe("queued");
    expect(s.controller.step().stage).toBe("legacy");
    expect(s.pending).toHaveLength(1);
  });
});
