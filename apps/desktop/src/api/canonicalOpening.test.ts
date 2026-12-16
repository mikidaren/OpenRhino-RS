import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { runCanonical, type OpenRectThroughRequest } from "./canonicalKernel";

const io = vi.hoisted(() => ({ worker:vi.fn(), native:vi.fn(), isNative:vi.fn() }));
vi.mock("./kernelWorker",()=>({ kernelWorker:()=>io.worker }));
vi.mock("./bridge",()=>({ isTauriRuntime:io.isNative }));
vi.mock("@tauri-apps/api/core",()=>({ invoke:io.native }));
beforeEach(()=>{vi.resetAllMocks();vi.stubGlobal("__CANONICAL_KERNEL__",true);});
afterEach(()=>vi.unstubAllGlobals());

// Abbreviated wire records, not a geometric solver. Opaque IDs and unordered rows.
function fixture() {
  const shellId="west", faceId="support-17";
  const request: OpenRectThroughRequest = {
    protocolVersion:1, unit:"m", op:"openRectThrough", shellId, faceId, localMin:[2,1], localMax:[4,2],
    body:{format:"tomo.brep/1", placement:{origin:{x:19,y:31,z:1.5},x_axis:{x:1,y:0,z:0},
      y_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}},
      shell:{id:shellId,topFace:faceId,faces:[faceId,"back"]},
      faces:[{id:faceId,loops:["old"]}],loops:[{id:"old",inner:false,first:"p"}],vertices:[],edges:[],coedges:[]},
  };
  const faces = ["back","a","b","c","d",faceId];
  const outer = {loopId:"old",inner:false,edgeIds:["o"],corners:[[0,0,.2]]};
  const reply = {
    protocolVersion:1, unit:"m", ok:true,
    body:{...structuredClone(request.body),shell:{id:shellId,topFace:faceId,faces},
      faces:[{id:"back",loops:["r"]},{id:faceId,loops:["old","q"]}],
      loops:[...request.body.loops,{id:"q",inner:true,first:"k"}]},
    localTopology:{shellId,topFaceId:faceId,volume:3.56,faces:faces.map(id=>({faceId:id,loops:[...(id===faceId ? [outer] : []), {
      loopId:id===faceId?"q":"r",inner:id===faceId,edgeIds:["1","2","3","4"],
      corners:[[4,1,.2],[2,1,.2],[2,2,.2],[4,2,.2]],
    }]}))},
    localMesh:{id:shellId,positions:[],indices:faces.flatMap(()=>[0,1,2])},triangleFaceIds:[...faces],
  };
  return {request,reply};
}

it("correlates the serialized request on both transports without modifying it",async()=>{
  const {request,reply}=fixture();
  const input=JSON.stringify(request);
  io.worker.mockResolvedValueOnce(JSON.stringify(reply));
  expect(await runCanonical(request)).toEqual(reply);
  expect(io.worker).toHaveBeenCalledWith(input);
  expect(JSON.stringify(request)).toBe(input);
  io.isNative.mockReturnValue(true);
  io.native.mockResolvedValueOnce(JSON.stringify(reply));
  const pending=runCanonical(request);
  request.localMin[0]=3;
  expect(await pending).toEqual(reply);
  expect(io.native).toHaveBeenCalledWith("body_command",{input});
});

it("rejects stale owners, uncut shells, unrelated windows and missing reveal owners",async()=>{
  type Case = ReturnType<typeof fixture>;
  const changes: ((f:Case)=>void)[] = [
    f=>{f.request.shellId="east";},
    f=>{f.request.faceId="back";},
    f=>{f.reply.body.shell.id="east";},
    f=>{f.reply.body.shell.topFace=f.reply.localTopology.topFaceId="back";},
    f=>{f.reply.body.placement.origin.x++;},
    f=>{f.reply.body.shell.faces=f.request.body.shell.faces;},
    f=>{f.reply.body.loops=[];},
    f=>{f.reply.triangleFaceIds[1]="back";},
    f=>{f.reply.localTopology.faces[5].loops.find(l=>l.loopId==="q")!.inner=false;},
    f=>{f.request.localMin[0]++;f.request.localMax[0]++;},
    f=>{f.reply.localTopology.faces[5].loops.find(l=>l.loopId==="q")!.corners[0]=[2,1,.2];},
  ];
  for (const change of changes) {
    const f=fixture();
    change(f);
    io.worker.mockResolvedValueOnce(JSON.stringify(f.reply));
    expect(await runCanonical(f.request)).toMatchObject({ok:false,error:"invalidKernelReply"});
  }
});

it("propagates the Rust refusal without retry or mesh fallback",async()=>{
  const failure={protocolVersion:1,unit:"m",ok:false,error:"unsupportedGeometry"};
  io.worker.mockResolvedValueOnce(JSON.stringify(failure));
  expect(await runCanonical(fixture().request)).toEqual(failure);
  expect(io.worker).toHaveBeenCalledTimes(1);
  expect(io.native).not.toHaveBeenCalled();
});

function secondOpening() {
  const { request:previous, reply:first } = fixture();
  const original = {loopId:"old",inner:false,edgeIds:["o"],corners:[[0,0,.2]]};
  const request:OpenRectThroughRequest = {...previous,body:first.body,localMin:[.5,.5],localMax:[1.5,1.5]};
  const reply = structuredClone(first);
  const wallIds = ["a2","b2","c2","d2"];
  reply.body.shell.faces.push(...wallIds);
  reply.body.faces.find(f=>f.id===request.faceId)!.loops.push("second");
  reply.body.loops.push({id:"second",inner:true,first:"use/second"});
  const cap = reply.localTopology.faces.find(f=>f.faceId===request.faceId)!;
  // The new hole is not last in either geometric order or face wire order.
  cap.loops.unshift({loopId:"second",inner:true,edgeIds:["1","2","3","4"],
    corners:[[1.5,.5,.2],[.5,.5,.2],[.5,1.5,.2],[1.5,1.5,.2]]});
  reply.localTopology.faces.push(...wallIds.map(faceId=>({faceId,loops:[original]})));
  reply.localTopology.volume = 3.36;
  reply.triangleFaceIds = [...reply.body.shell.faces];
  reply.localMesh.indices = reply.triangleFaceIds.flatMap(()=>[0,1,2]);
  return {request,reply};
}

it("correlates the second opening by the new loop ID despite shuffled cap topology",async()=>{
  const {request,reply} = secondOpening();
  io.worker.mockResolvedValueOnce(JSON.stringify(reply));
  expect(await runCanonical(request)).toEqual(reply);
});

it.each(["old opening matches request", "prior opening missing"])(
  "rejects a second opening when %s",async reason=>{
    const {request,reply} = secondOpening();
    if (reason==="old opening matches request") {
      request.localMin = [2,1];
      request.localMax = [4,2];
    } else {
      const face = reply.body.faces.find(f=>f.id===request.faceId)!;
      face.loops = face.loops.filter(id=>id!=="q");
      const cap = reply.localTopology.faces.find(f=>f.faceId===request.faceId)!;
      cap.loops = cap.loops.filter(loop=>loop.loopId!=="q");
    }
    io.worker.mockResolvedValueOnce(JSON.stringify(reply));
    expect(await runCanonical(request)).toMatchObject({ok:false,error:"invalidKernelReply"});
  });
