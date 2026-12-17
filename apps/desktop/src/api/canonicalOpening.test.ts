import {afterEach, beforeEach, expect, it, vi} from "vitest";
import {runCanonical, type CanonicalBody, type CanonicalReply, type OpenRectThroughRequest} from "./canonicalKernel";
import witness from "./canonicalOpeningWitness.json";

const io = vi.hoisted(() => ({worker:vi.fn(), native:vi.fn(), isNative:vi.fn()}));
vi.mock("./kernelWorker",()=>({kernelWorker:()=>io.worker}));
vi.mock("./bridge",()=>({isTauriRuntime:io.isNative}));
vi.mock("@tauri-apps/api/core",()=>({invoke:io.native}));
beforeEach(()=>{vi.resetAllMocks();vi.stubGlobal("__CANONICAL_KERNEL__",true);});
afterEach(()=>vi.unstubAllGlobals());

type Cut = Extract<CanonicalReply,{ok:true}>;
// A synthetic placed wall captured via the native public wire (protocol v1).
function fixture(n:"first"|"second" = "first") {
  const body = structuredClone(n==="first" ? witness.base : witness.first.body) as unknown as CanonicalBody;
  const reply = structuredClone(witness[n]) as unknown as Cut;
  const request:OpenRectThroughRequest = {
    protocolVersion:1, unit:"m", op:"openRectThrough", body,
    shellId:body.shell.id, faceId:body.shell.topFace,
    localMin:n==="first" ? [2,1] : [.5,.5],
    localMax:n==="first" ? [4,2] : [1.5,1.5],
  };
  return {request,reply};
}

type Case = ReturnType<typeof fixture>;
const cap = ({request,reply}:Case) => reply.localTopology.faces.find(f=>f.faceId===request.faceId)!;
const graphCap = (body:CanonicalBody) => body.faces.find(f=>f.id===body.shell.topFace)!;
const inner = (f:Case) => cap(f).loops.filter(l=>l.inner);
const fresh = (f:Case) => inner(f).find(l=>!graphCap(f.request.body).loops.includes(l.loopId))!;
const oldVertex = (f:Case) => {
  const prior = f.request.body.vertices.find(v=>v.point[0]===2 && v.point[1]===1)!;
  return f.reply.body.vertices.find(v=>v.id===prior.id)!;
};
const fail = {ok:false,error:"invalidKernelReply"};

it.each(["first","second"] as const)("correlates the %s serialized cut on web and native",async n=>{
  const {request,reply}=fixture(n);
  const input=JSON.stringify(request);
  io.worker.mockResolvedValueOnce(JSON.stringify(reply));
  expect(await runCanonical(request)).toEqual(reply);
  expect(io.worker).toHaveBeenCalledWith(input);
  expect(JSON.stringify(request)).toBe(input);
  io.isNative.mockReturnValue(true);
  io.native.mockResolvedValueOnce(JSON.stringify(reply));
  const pending=runCanonical(request);
  request.localMin[0]+=.25;
  expect(await pending).toEqual(reply);
  expect(io.native).toHaveBeenCalledWith("body_command",{input});
});

it("finds the new loop by durable ID independent of table order or seam",async()=>{
  const {request,reply}=fixture("second");
  for (const body of [request.body,reply.body]) {
    for (const table of [body.vertices,body.edges,body.coedges,body.loops,body.faces,body.shell.faces]) table.reverse();
    for (const f of body.faces) f.loops.reverse();
  }
  for (const f of reply.localTopology.faces.reverse()) {
    for (const l of f.loops.reverse()) {
      l.corners.push(l.corners.shift()!);
      l.edgeIds.push(l.edgeIds.shift()!);
    }
  }
  io.worker.mockResolvedValueOnce(JSON.stringify(reply));
  expect(await runCanonical(request)).toEqual(reply);
});

it("rejects stale owners, uncut shells, unrelated windows and missing reveal owners",async()=>{
  const changes: ((f:Case)=>void)[] = [
    f=>{f.request.shellId="wrong shell";},
    f=>{f.request.faceId="wrong cap";},
    f=>{f.reply.body.shell.id="wrong shell";},
    f=>{f.reply.body.shell.topFace=f.reply.localTopology.topFaceId="wrong cap";},
    f=>{f.reply.body.placement.origin.x++;},
    f=>{f.reply.body.shell.faces=f.request.body.shell.faces;},
    f=>{f.reply.body.loops=[];},
    f=>{
      const added=f.reply.body.shell.faces.find(id=>!f.request.body.shell.faces.includes(id))!;
      f.reply.triangleFaceIds=f.reply.triangleFaceIds.map(id=>id===added ? f.request.faceId : id);
    },
    f=>{fresh(f).inner=false;},
    f=>{f.request.localMin[0]++;f.request.localMax[0]++;},
    f=>{const l=fresh(f);l.corners[0]=[...l.corners[1]];},
  ];
  for (const change of changes) {
    const f=fixture();
    change(f);
    io.worker.mockResolvedValueOnce(JSON.stringify(f.reply));
    expect(await runCanonical(f.request)).toMatchObject(fail);
  }
});

it("rejects a second-cut receipt that moves, removes or renames the first opening",async()=>{
  const changes: ((f:Case)=>void)[] = [
    f=>{oldVertex(f).point[1]+=.125;},
    f=>{cap(f).loops=cap(f).loops.filter(l=>!l.inner || l.loopId===fresh(f).loopId);},
    f=>{inner(f).find(l=>l.loopId!==fresh(f).loopId)!.corners[0][0]+=.125;},
    f=>{
      const prior=inner(f).find(l=>l.loopId!==fresh(f).loopId)!;
      const oldLoop=f.reply.body.loops.find(l=>l.id===prior.loopId)!;
      oldLoop.first=f.reply.body.loops.find(l=>l.id===fresh(f).loopId)!.first;
    },
    f=>{
      const prior=inner(f).find(l=>l.loopId!==fresh(f).loopId)!;
      const id=prior.loopId;
      f.reply.body.loops.find(l=>l.id===id)!.id=prior.loopId="renamed";
      const face=graphCap(f.reply.body);
      face.loops=face.loops.map(l=>l===id ? "renamed" : l);
    },
    f=>{
      const freshIds=new Set(f.reply.body.vertices
        .filter(v=>!f.request.body.vertices.some(prior=>prior.id===v.id)).map(v=>v.id));
      f.reply.body.vertices.find(v=>freshIds.has(v.id) && v.point[2]>0)!.point[0]+=.125;
    },
    f=>{
      const bottom=f.reply.localTopology.faces.find(t=>t.faceId!==f.request.faceId && t.loops.length===3)!;
      const old=f.request.body.faces.find(r=>r.id===bottom.faceId)!;
      bottom.loops.find(l=>!old.loops.includes(l.loopId))!.corners[0][2]=.1;
    },
  ];
  for (const change of changes) {
    const f=fixture("second");
    change(f);
    io.worker.mockResolvedValueOnce(JSON.stringify(f.reply));
    expect(await runCanonical(f.request)).toMatchObject(fail);
  }
});

it("propagates a Rust overlap refusal without retry or mesh fallback",async()=>{
  const failure={protocolVersion:1,unit:"m",ok:false,error:"invalidProfile"};
  io.worker.mockResolvedValueOnce(JSON.stringify(failure));
  expect(await runCanonical(fixture("second").request)).toEqual(failure);
  expect(io.worker).toHaveBeenCalledTimes(1);
  expect(io.native).not.toHaveBeenCalled();
});
