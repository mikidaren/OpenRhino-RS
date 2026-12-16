import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { runCanonical, type CanonicalBody, type CanonicalReply } from "./canonicalKernel";
import type { SplitIdentity, SplitReply, SplitRequest } from "./canonicalSplit";

const io = vi.hoisted(() => ({ worker:vi.fn(), native:vi.fn(), isNative:vi.fn() }));
vi.mock("./kernelWorker",()=>({ kernelWorker:()=>io.worker }));
vi.mock("./bridge",()=>({ isTauriRuntime:io.isNative }));
vi.mock("@tauri-apps/api/core",()=>({ invoke:io.native }));
beforeEach(()=>{vi.resetAllMocks();vi.stubGlobal("__CANONICAL_KERNEL__",true);});
afterEach(()=>vi.unstubAllGlobals());

type Part = Extract<CanonicalReply, {ok:true}>;
type Success = Extract<SplitReply, {ok:true}>;

// Synthetic Box graph. The wire fixture, not the production adapter, assigns
// roles and builds placeholder derived meshes. There is no tessellation here.
function fixture() {
  const envelope = {protocolVersion:1,unit:"m"} as const;
  const body:CanonicalBody = {format:"tomo.brep/1",shell:{id:"source",topFace:"",faces:[]},
    placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},
      y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    vertices:[],edges:[],coedges:[],loops:[],faces:[]};
  type Kind = SplitIdentity["split"][number]["kind"];
  type Half = SplitIdentity["preserved"][number]["half"];
  const relation: [string,Kind,Half?][] = [["source","shell"]];
  const mint = (kind:Kind, points:number[]) => {
    const id = "opaque:"+relation.length;
    const half = points.every(n=>n<4) ? "lower" : points.every(n=>n>=4) ? "upper" : undefined;
    relation.push([id,kind,half]);
    return id;
  };
  for(let n=0;n<8;n++) body.vertices.push({
    id:mint("vertex",[n]),point:[n%4===1||n%4===2 ? 1 : 0,n%4>=2 ? 1 : 0,n>=4 ? 2 : 0],
  });
  const mates = new Map<string,CanonicalBody["coedges"][number]>();
  const rings = [[0,3,2,1],[4,5,6,7],[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7]];
  for (const ring of rings) {
    const face = mint("face",ring), loop = mint("loop",ring);
    const uses = ring.map((a,i)=>{
      const b = ring[(i+1)%4]!, key = Math.min(a,b)+":"+Math.max(a,b);
      const twin = mates.get(key);
      const c = {id:mint("coedge",[a,b]),edge:twin?.edge ?? mint("edge",[a,b]),
        next:"",twin:twin?.id ?? "",reversed:!!twin};
      if (twin) twin.twin = c.id;
      else {
        body.edges.push({id:c.edge,start:body.vertices[a]!.id,end:body.vertices[b]!.id});
        mates.set(key,c);
      }
      return c;
    });
    uses.forEach((c,i)=>c.next=uses[(i+1)%4]!.id);
    body.coedges.push(...uses);
    body.loops.push({id:loop,first:uses[0]!.id,inner:false});
    body.faces.push({id:face,loops:[loop]});
    body.shell.faces.push(face);
  }
  body.shell.topFace = body.shell.faces[1]!;
  const req:SplitRequest = {...envelope,op:"splitThickness",body,z:1,lowerShellId:"lo",upperShellId:"hi"};
  const identity:SplitIdentity = {preserved:[],split:[],created:[]};
  const names = {lower:new Map<string,string>(),upper:new Map<string,string>()};
  for (const [id,kind,owner] of relation) {
    const lower = owner==="lower" ? id : kind==="shell" ? "lo" : "L/"+id;
    const upper = owner==="upper" ? id : kind==="shell" ? "hi" : "U/"+id;
    names.lower.set(id,lower);
    names.upper.set(id,upper);
    if (owner) {
      identity.preserved.push({id,kind,half:owner});
      identity.created.push({id:owner==="lower" ? upper : lower,kind,half:owner==="lower" ? "upper" : "lower"});
    } else identity.split.push({source:id,kind,lower,upper});
  }
  function part(half:Half):Part {
    const graph:CanonicalBody = JSON.parse(JSON.stringify(body,(_,value)=>names[half].get(value) ?? value));
    if (half==="upper") graph.placement.origin.z = 1;
    for (const row of graph.vertices) if (row.point[2]) row.point[2] = 1;
    const {id,faces,topFace} = graph.shell;
    return {...envelope,ok:true,body:graph,triangleFaceIds:faces,
      localTopology:{shellId:id,topFaceId:topFace,volume:1,faces:graph.faces.map(f=>({
        faceId:f.id,loops:[{loopId:f.loops[0]!,inner:false,edgeIds:[],corners:[]}],
      }))},
      localMesh:{id,name:id,layer:"Default",color:[1,1,1],positions:[[0,0,0],[1,0,0],[0,1,0]],
        normals:[[0,0,1],[0,0,1],[0,0,1]],edges:[[0,0,0],[1,0,0]],indices:faces.flatMap(()=>[0,1,2])},
    };
  }
  const reply:Success = {...envelope,ok:true,identity,lower:part("lower"),upper:part("upper")};
  return {req,reply};
}

it("retains the two descendants of a wall across table reorder and cap seam changes",async()=>{
  const {req,reply} = fixture();
  for (const {body} of [reply.lower,reply.upper]) {
    for (const table of [body.vertices,body.edges,body.coedges,body.loops,body.faces]) table.reverse();
    for (const rim of body.loops) rim.first = body.coedges.find(c=>c.id===rim.first)!.next;
    body.shell.faces.reverse();
  }
  io.worker.mockResolvedValueOnce(JSON.stringify(reply));
  expect(await runCanonical(req)).toEqual(reply);
  expect(reply.identity.split.filter(r=>r.kind==="face")).toHaveLength(4);
});

it("rejects legal child geometry whose preserved base vertex IDs have been exchanged",async()=>{
  const {req,reply} = fixture();
  const {vertices,edges} = reply.lower.body;
  const [a,b] = vertices.filter(v=>v.point[2]===0).map(v=>v.id);
  const rename = (id:string)=>id===a ? b! : id===b ? a! : id;
  // Rename all references consistently: this is still the same geometric
  // box, and ID coverage is unchanged. The old IDs now own different corners.
  for (const v of vertices) v.id = rename(v.id);
  for (const e of edges) {e.start=rename(e.start); e.end=rename(e.end);}
  io.worker.mockResolvedValueOnce(JSON.stringify(reply));
  expect(await runCanonical(req)).toMatchObject({ok:false,error:"invalidKernelReply"});
});

it("rejects swapped split coedge descendants even when they share the same edge",async()=>{
  const {req,reply} = fixture();
  const split = reply.identity.split.filter(row=>row.kind==="coedge");
  const owner = (id:string)=>reply.upper.body.coedges.find(c=>c.id===id)!.edge;
  const first = split[0]!;
  const other = split.find(r=>r!==first && owner(r.upper)===owner(first.upper))!;
  [first.upper,other.upper] = [other.upper,first.upper];
  io.isNative.mockReturnValue(true);
  io.native.mockResolvedValueOnce(JSON.stringify(reply));
  expect(await runCanonical(req)).toMatchObject({ok:false,error:"invalidKernelReply"});
});

it("rejects assigning a loop ID to another closed coedge cycle",async()=>{
  const {req,reply} = fixture();
  const [a,b] = reply.identity.split.filter(r=>r.kind==="loop")
    .slice(0,2).map(r=>reply.upper.body.loops.find(l=>l.id===r.upper)!);
  [a!.first,b!.first] = [b!.first,a!.first];
  io.worker.mockResolvedValueOnce(JSON.stringify(reply));
  expect(await runCanonical(req)).toMatchObject({ok:false,error:"invalidKernelReply"});
});
