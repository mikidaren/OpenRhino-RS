import { describe,expect,it,vi } from "vitest";
import { createOpenGate,readOpenFile } from "../projectOpen";
import { makeBox } from "../../core/geometry/meshBuilders";
import { serializeTomo3DProject,serializeTomo3DProjectStrict,deserializeTomo3DProject } from "../../core/projectIO";
import type { CanonicalBody } from "../../api/canonicalKernel";
import type { ExactBox } from "./canonicalArchive";
import { restoreExact } from "./prismPilot";

// Only schema-5's disabled read path needs this mock; the ownership and
// witnessed-face suite stays separate and loads no mocked canonical runtime.
vi.mock("../../api/canonicalKernel",()=>({isCanonicalArchiveReadEnabled:()=>false,isCanonicalKernelEnabled:()=>false,runCanonical:vi.fn()}));

function cacheOf(id:string,width:number,depth:number,height:number){
  return {...makeBox(width,depth,height,{x:0,y:0,z:height/2}),id};
}
function opaquePrism(){
  const id="b1";
  const mesh={...cacheOf(id,6,4,3),name:"Pilot",layer:"Default"};
  const entry:ExactBox={version:1,unit:"m",body:{shellId:id,solid:{opaque:true}}};
  return {mesh,entry};
}

describe('canonical schema 5 loader ownership and rejection',()=>{
  // Only the loader boundary is under test. Browser smoke uses real Rust graphs.
  const id="sample";
  const mesh=cacheOf(id,2,3,4);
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
});

describe('ordinary and opaque prism project envelopes',()=>{
  it("preserves the opaque owner beside the cache; acceptance still requires Rust read",()=>{
    const {mesh,entry}=opaquePrism();
    const exactBodies=[entry];
    const input={meshes:[mesh],exactBodies};
    const result=deserializeTomo3DProject(serializeTomo3DProjectStrict(input));
    if(!result.ok) throw Error(result.error);
    expect(result.project).toHaveProperty("exactBodies",exactBodies);
  });

  it("reserves numeric v3 for exact bodies, never downgrading them through graph migration",()=>{
    const {mesh,entry}=opaquePrism();
    const ordinary=JSON.parse(serializeTomo3DProjectStrict({meshes:[mesh]}));
    expect(ordinary.schemaVersion).toBe(2);
    expect(ordinary).not.toHaveProperty("exactBodies");
    const exactBodies=[entry];
    const exact=JSON.parse(serializeTomo3DProjectStrict({meshes:[mesh],exactBodies}));
    expect(exact.schemaVersion).toBe(3);
    for(const schemaVersion of [1,"1",2,"2",undefined,"3",4])
      expect(deserializeTomo3DProject(JSON.stringify({...exact,schemaVersion})).ok).toBe(false);
    for(const invalid of [undefined,null,[],[...exactBodies,...exactBodies]])
      expect(deserializeTomo3DProject(JSON.stringify({...exact,exactBodies:invalid})).ok).toBe(false);
    expect(()=>serializeTomo3DProject({...exact,exactBodies:[]})).toThrow();
    expect(()=>serializeTomo3DProject({...exact,exactBodies:undefined})).toThrow();
  });

  it("rejects unrecognized exact envelope fields before producing a replacement project",()=>{
    const {mesh,entry}=opaquePrism();
    const saved=serializeTomo3DProjectStrict({meshes:[mesh],exactBodies:[entry]});
    const file=JSON.parse(saved);
    for(const fields of [{placement:{translation:[5,0,0]}},{future:null},{body:undefined},{unit:"mm"},{version:2}]){
      const exactBodies=[{...entry,...fields}];
      const candidate={...file,exactBodies};
      const before=structuredClone(candidate);
      const result=deserializeTomo3DProject(JSON.stringify(candidate));
      expect(result.ok).toBe(false);
      expect(result).not.toHaveProperty("project");
      expect(()=>serializeTomo3DProjectStrict(candidate)).toThrow();
      expect(candidate).toEqual(before);
    }
    expect(deserializeTomo3DProject(saved).ok).toBe(true);
  });
});
