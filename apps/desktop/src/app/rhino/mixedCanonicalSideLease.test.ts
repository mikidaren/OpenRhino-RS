import {expect,it,vi} from "vitest";
import type {CanonicalBody,CanonicalReply} from "../../api/canonicalKernel";
import type {HandleHost} from "../../api/canonicalHandles";
import geometry from "../../api/canonicalBoxSideWitness.json";
import {makeBox} from "../../core/geometry/meshBuilders";
import {DocumentStore} from "../documentStore";
import {ExactDocumentRegistry} from "./exactDocument";
import type {ExactScope,Host} from "./exactRequest";
import {canonicalPart} from "./prismPilot";
import {ResizeRuntime} from "./resizeLease";

type Sample={faceId:string;distance:number;reply:Extract<CanonicalReply,{ok:true}>};
const {faceId,distance,reply}=(geometry.samples as unknown as Sample[])[0]!; // real Rust, local +X points along world +Y

it.each([false,true])("commits only the picked mixed Box unless acknowledgement moves its opposite plane (%s)",async forged=>{
  const body=structuredClone(geometry.before) as unknown as CanonicalBody;
  const originalSupport=([x,y,z]:number[]):[number,number,number]=>[Math.min(x!,4),y!,z!];
  const {owner,mesh}=canonicalPart({...reply,body,localTopology:{...reply.localTopology,volume:144},
    localMesh:{...reply.localMesh,positions:reply.localMesh.positions.map(originalSupport),
      edges:reply.localMesh.edges.map(originalSupport)}},"L");
  const ordinary={...makeBox(1,2,3,{x:90,y:180,z:4}),id:"ordinary",layer:"L"};
  const line={id:"guide",kind:"Line" as const,closed:false,points:[{x:95,y:180,z:0},{x:95,y:184,z:0}]};
  const store=new DocumentStore<null>(),capture=()=>null,publish=()=>{};
  expect(store.commit({exactRegistry:ExactDocumentRegistry.fromMixed([owner]),sceneMeshes:[ordinary,mesh],
    sceneCurves:[line]},capture,publish,"replace")).toBe(true);
  const before=store.getSnapshot();
  const face:ExactScope["face"]={kind:"face",meshId:mesh.id,triangleIndices:[owner.triangleFaceIds.indexOf(faceId)],
    vertexIndices:[],area:18,normal:[0,1,0],centroid:[101.5,204,5]};
  const pick={current:()=>true};
  const read=():ExactScope=>{
    const s=store.getSnapshot();
    return {session:store.session,revision:store.revision,registry:s.exactRegistry,meshes:s.sceneMeshes,curves:s.sceneCurves,
      selection:[],curveSelection:[],face,pick,mode:"extend",layers:[{name:"L",color:[0,0,0]}],activeLayer:"L",
      hidden:[],locked:[],deleted:[],hiddenCurves:[],lockedCurves:[],busy:false,mixed:false,extras:false};
  };
  const commit=vi.fn<Host["commit"]>(patch=>{expect(store.commit(patch,capture,publish)).toBe(true);});
  const local=reply.localMesh;
  const display={volume:reply.localTopology.volume,placement:reply.body.placement,triangleFaceIds:reply.triangleFaceIds,
    mesh:{positions:new Float32Array(local.positions.flat()),normals:new Float32Array(local.normals.flat()),
      edges:new Float32Array(local.edges.flat()),indices:new Uint32Array(local.indices)}};
  const candidate=structuredClone(reply.body);
  if(forged) for(const vertex of candidate.vertices) if(vertex.point[0]===-4) vertex.point[0]= -4.25;
  const runtime=new ResizeRuntime((bridge:HandleHost)=>({close:()=>{},preview:async()=>({...display,ticket:"side"}),
    async commit(){if(!bridge.compareAndSwap(bridge.current(),mesh.id,{...display,body:candidate})) throw Error("worker acknowledgement rejected");}}));
  const lease=runtime.start("ExactResize "+distance,{read,commit,log:()=>{}},()=>true);
  const preview=await lease.preview();
  expect(preview.patch.sceneMeshes[0]).toBe(ordinary);
  expect(store.getSnapshot()).toBe(before);
  if(forged) {
    await expect(lease.confirm()).rejects.toThrow("worker acknowledgement rejected");
    expect(store.getSnapshot()).toBe(before);
    expect(store.undo(capture,publish)).toBe(false);
    return;
  }
  await lease.confirm();
  expect(commit).toHaveBeenCalledTimes(1);
  const after=store.getSnapshot();
  expect(after.exactRegistry?.get(mesh.id)?.archive.body).toBe(candidate);
  expect(after.sceneMeshes[0]).toBe(ordinary);
  expect(after.sceneCurves[0]).toBe(line);
  const supports=after.sceneMeshes[1]!.positions.map(p=>p[1]);
  expect([Math.min(...supports),Math.max(...supports)]).toEqual([196,204.25]);
  expect(store.undo(capture,publish)).toBe(true);
  expect(store.getSnapshot().exactRegistry).toBe(before.exactRegistry);
  expect(store.getSnapshot().sceneMeshes[1]).toBe(mesh);
  expect(store.undo(capture,publish)).toBe(false);
});
