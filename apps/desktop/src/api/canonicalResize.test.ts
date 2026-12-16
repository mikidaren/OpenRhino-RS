import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { runCanonical, type CanonicalReply, type CanonicalRequest } from "./canonicalKernel";

const io = vi.hoisted(() => ({worker:vi.fn(),native:vi.fn(),isNative:vi.fn()}));
vi.mock("./kernelWorker",()=>({kernelWorker:()=>io.worker}));
vi.mock("./bridge",()=>({isTauriRuntime:io.isNative}));
vi.mock("@tauri-apps/api/core",()=>({invoke:io.native}));
beforeEach(()=>{vi.resetAllMocks();vi.stubGlobal("__CANONICAL_KERNEL__",true);});
afterEach(()=>vi.unstubAllGlobals());

type Resize = Extract<CanonicalRequest,{op:"resizeFace"}>;
type Success = Extract<CanonicalReply,{ok:true}>;

// Abbreviated transport graph on a vertical work plane. Shape certification,
// volumes and production tessellation remain in the real Rust kernel.
function fixture() {
  const id="opaque-body", faceId="outer-support", volume=4;
  const req:Resize = {protocolVersion:1,unit:"m",op:"resizeFace",faceId,distance:-.125,
    body:{format:"tomo.brep/1", shell:{id,topFace:faceId,faces:[faceId,"bottom"]},
      placement:{origin:{x:19,y:31,z:1.5},x_axis:{x:1,y:0,z:0},
        y_axis:{x:0,y:0,z:1},normal:{x:0,y:-1,z:0}},
      vertices:[{id:"foot",point:[0,0,0]},{id:"corn",point:[0,0,.5]},{id:"opening",point:[2,1,.5]}],
      edges:[{id:"rise",start:"foot",end:"corn"},{id:"reveal",start:"corn",end:"opening"}],
      coedges:[{id:"u",edge:"reveal",reversed:false,next:"v",twin:"v"},
        {id:"v",edge:"reveal",reversed:true,next:"u",twin:"u"}],
      loops:[{id:"out",inner:false,first:"u"},{id:"in",inner:true,first:"v"},{id:"base",inner:false,first:"v"}],
      faces:[{id:faceId,loops:["out","in"]},{id:"bottom",loops:["base"]}],
    },
  };
  function reply(distance=req.distance):Success {
    const body=structuredClone(req.body);
    for(const v of body.vertices) if(v.point[2]>0) v.point[2]+=distance;
    const triangleFaceIds=body.shell.faces;
    return {protocolVersion:1,unit:"m",ok:true,body,triangleFaceIds,
      localTopology:{shellId:id,topFaceId:faceId,volume,faces:body.faces.map(f=>({faceId:f.id,
        loops:f.loops.map(loopId=>({loopId,inner:loopId==="in",edgeIds:[],corners:[]})),
      }))},
      localMesh:{id,name:"",layer:"Default",color:[1,1,1],positions:[[0,0,0],[1,0,0],[0,1,0]],
        normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2,0,1,2],edges:[[0,0,0],[1,0,0]]},
    };
  }
  return {req,reply};
}

it("accepts the signed local cap edit with opaque IDs even when record tables are reordered",async()=>{
  const {req,reply}=fixture(), correct=reply();
  for (const rows of [correct.body.vertices,correct.body.edges,correct.body.coedges,
    correct.body.loops,correct.body.faces]) rows.reverse();
  io.worker.mockResolvedValueOnce(JSON.stringify(correct));
  expect(await runCanonical(req)).toEqual(correct);
});

it.each([["a stale read",0,false],["another resize",.25,true]] as const)(
  "rejects %s of the same shell and face",async (_,distance,native)=>{
    const {req,reply}=fixture();
    io.isNative.mockReturnValue(native);
    (native ? io.native : io.worker).mockResolvedValueOnce(JSON.stringify(reply(distance)));
    expect(await runCanonical(req)).toMatchObject({ok:false,error:"invalidKernelReply"});
  });

const changes: [string,(r:Success)=>void][] = [
  ["base vertex",r=>{r.body.vertices[0]!.point[2]=.125;}],
  ["hole vertex",r=>{r.body.vertices[2]!.point[2]=.5;}],
  ["edge endpoint",r=>{r.body.edges[0]!.end="opening";}],
  ["coedge orientation",r=>{r.body.coedges[0]!.reversed=true;}],
  ["inner loop",r=>{r.body.faces[0]!.loops.pop();}],
];
it.each(changes)("rejects a changed %s, not just the wrong shell ID",async (_,mutate)=>{
  const {req,reply}=fixture(), bad=reply();
  mutate(bad);
  io.worker.mockResolvedValueOnce(JSON.stringify(bad));
  expect(await runCanonical(req)).toMatchObject({ok:false,error:"invalidKernelReply"});
});

function baseFixture() {
  const {req,reply}=fixture();
  const graph=req.body;
  req.faceId="bottom";
  graph.vertices.push({id:"p",point:[1,0,0]},{id:"q",point:[0,1,0]});
  for(const [i,start,end] of [[0,"foot","p"],[1,"p","q"],[2,"q","foot"]] as const) {
    graph.edges.push({id:"bottom-edge-"+i,start,end});
    graph.coedges.push({id:"bottom-use-"+i,edge:"bottom-edge-"+i,reversed:false,
      next:"bottom-use-"+((i+1)%3),twin:"unused-side-"+i});
  }
  graph.loops.find(x=>x.id==="base")!.first="bottom-use-0";
  const ok=reply();
  ok.body.placement.origin.y -= .5-(.5+req.distance);
  return {req,ok};
}

it.each([false,true])("accepts a base edit with its shifted frame (native = %s)",async native=>{
  const {req,ok}=baseFixture();
  io.isNative.mockReturnValue(native);
  (native ? io.native : io.worker).mockResolvedValueOnce(JSON.stringify(ok));
  expect(await runCanonical(req)).toEqual(ok);
});

it.each(["unshifted frame","moved remote cap","side picked"])("rejects a base-sized receipt with a %s",async kind=>{
  const {req,ok}=baseFixture();
  if (kind==="unshifted frame") ok.body.placement=structuredClone(req.body.placement);
  if (kind==="moved remote cap") ok.body.vertices.find(v=>v.id==="corn")!.point[2]+=.05;
  if (kind==="side picked") {
    // Same id, but its cycle no longer lies on the base support.
    for (const graph of [req.body,ok.body])
      graph.edges.find(e=>e.id==="bottom-edge-0")!.end="corn";
  }
  io.worker.mockResolvedValueOnce(JSON.stringify(ok));
  expect(await runCanonical(req)).toMatchObject({ok:false,error:"invalidKernelReply"});
});
