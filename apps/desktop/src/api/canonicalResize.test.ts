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
