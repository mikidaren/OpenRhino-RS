import { expect, it } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import { serializeOpenRhinoProject,serializeOpenRhinoProjectStrict,deserializeOpenRhinoProject } from "../../core/projectIO";

it("preserves the opaque owner beside the cache; acceptance still requires Rust read",()=>{
  const shellId="b1";
  const exactBodies:[import("./prismArchive").ExactBox]=[{version:1 as const,unit:"m" as const,body:{shellId,solid:{opaque:true}}}];
  const mesh={...makeBox(6,4,3,{x:0,y:0,z:1.5}),id:shellId,name:"Pilot",layer:"Default"};
  const input={meshes:[mesh],exactBodies};
  const result=deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict(input));
  if(!result.ok) throw Error(result.error);
  expect(result.project).toHaveProperty("exactBodies",exactBodies);
});

it("reserves numeric v3 for exact bodies, never downgrading them through graph migration",()=>{
  const mesh={...makeBox(6,4,3,{x:0,y:0,z:1.5}),id:"b1",name:"Pilot",layer:"Default"};
  const ordinary=JSON.parse(serializeOpenRhinoProjectStrict({meshes:[mesh]}));
  expect(ordinary.schemaVersion).toBe(2);
  expect(ordinary).not.toHaveProperty("exactBodies");
  const exactBodies:[import("./prismArchive").ExactBox]=[{version:1,unit:"m",body:{shellId:"b1",solid:{opaque:true}}}];
  const exact=JSON.parse(serializeOpenRhinoProjectStrict({meshes:[mesh],exactBodies}));
  expect(exact.schemaVersion).toBe(3);
  for(const schemaVersion of [1,"1",2,"2",undefined,"3",4])
    expect(deserializeOpenRhinoProject(JSON.stringify({...exact,schemaVersion})).ok).toBe(false);
  for(const invalid of [undefined,null,[],[...exactBodies,...exactBodies]])
    expect(deserializeOpenRhinoProject(JSON.stringify({...exact,exactBodies:invalid})).ok).toBe(false);
  expect(()=>serializeOpenRhinoProject({...exact,exactBodies:[]})).toThrow();
  expect(()=>serializeOpenRhinoProject({...exact,exactBodies:undefined})).toThrow();
});

it("rejects unrecognized exact envelope fields before producing a replacement project",()=>{
  const mesh={...makeBox(6,4,3,{x:0,y:0,z:1.5}),id:"b1",name:"Pilot",layer:"Default"};
  const entry={version:1,unit:"m",body:{shellId:"b1",solid:{opaque:true}}} as const;
  const saved=serializeOpenRhinoProjectStrict({meshes:[mesh],exactBodies:[entry]});
  const file=JSON.parse(saved);
  for(const fields of [{placement:{translation:[5,0,0]}},{future:null},{body:undefined},{unit:"mm"},{version:2}]){
    const exactBodies=[{...entry,...fields}];
    const candidate={...file,exactBodies};
    const before=structuredClone(candidate);
    const result=deserializeOpenRhinoProject(JSON.stringify(candidate));
    expect(result.ok).toBe(false);
    expect(result).not.toHaveProperty("project");
    expect(()=>serializeOpenRhinoProjectStrict(candidate)).toThrow();
    expect(candidate).toEqual(before);
  }
  expect(deserializeOpenRhinoProject(saved).ok).toBe(true);
});
