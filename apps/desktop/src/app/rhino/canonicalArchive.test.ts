import {createOpenGate,readOpenFile} from "../projectOpen";
import {expect,it,vi} from "vitest";
import {makeBox} from "../../core/geometry/meshBuilders";
import {serializeTomo3DProject,deserializeTomo3DProject} from "../../core/projectIO";
import type {CanonicalBody} from "../../api/canonicalKernel";
import {restoreExact} from "./prismPilot";

vi.mock("../../api/canonicalKernel",()=>({isCanonicalArchiveReadEnabled:()=>false,isCanonicalKernelEnabled:()=>false,runCanonical:vi.fn()}));

// Only the loader boundary is under test. Browser smoke uses real Rust graphs.
const id="sample";
const mesh={...makeBox(2,3,4,{x:0,y:0,z:2}),id};
const graph={format:"tomo.brep/1",shell:{id}} as CanonicalBody;
const state={meshes:[mesh],canonicalBodies:[graph]};
const file=JSON.parse(serializeTomo3DProject(state));

it("requires one authority; never accepts canonical records on mesh or legacy schemas",()=>{
  expect(file.schemaVersion).toBe(5);
  expect(file).not.toHaveProperty("exactBodies");
  for(const invalid of [
    ...[1,2,3,4,"5"].map(schemaVersion=>({...file,schemaVersion})),
    {...file,exactBodies:[]},{...file,canonicalBodies:[]},{...file,canonicalBodies:undefined},
    {...file,canonicalBodies:[{...graph,shell:{id:"other"}}]},
    {...file,canonicalBodies:[graph,graph],meshes:[mesh,mesh]},
  ]){
    expect(deserializeTomo3DProject(JSON.stringify(invalid)).ok).toBe(false);
    expect(()=>serializeTomo3DProject(invalid)).toThrow();
  }
  expect(deserializeTomo3DProject(JSON.stringify({...file,schemaVersion:undefined})).ok).toBe(false);
});
it("refuses a schema 5 open when disabled instead of publishing display caches",()=>{
  const decoded=deserializeTomo3DProject(JSON.stringify(file));
  if(!decoded.ok)throw Error(decoded.error);
  expect(()=>restoreExact(decoded.project,()=>true)).toThrow(/canonical B-Rep/);
});

it("does not offer renamed damaged canonical projects as plain CAD",async()=>{
  const stamp={session:{},revision:0,graph:{}};
  const ticket=createOpenGate(()=>stamp)();
  const file={name:"scene.json",text:async()=>JSON.stringify({canonicalBodies:[],asset:{version:"2.0"}})};
  expect(await readOpenFile(ticket,file,true)).toMatchObject({kind:"error"});
});
