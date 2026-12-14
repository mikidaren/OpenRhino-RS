import { expect, it, vi } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import { serializeOpenRhinoProject, serializeOpenRhinoProjectStrict, deserializeOpenRhinoProject,
  type OpenRhinoProjectFile } from "../../core/projectIO";
import { DocumentHistory } from "../documentHistory";
import { ExactDocumentRegistry, restoreExactDocument } from "./exactDocument";
import { type ExactBox, type ExactOwner } from "./prismArchive";

// Opaque test bodies stand in for already accepted kernel results. The read
// double below exercises publication and ID matching, not B-Rep validation.
function owner(shellId:string,version:ExactBox["version"]=1,volume=6): ExactOwner {
  const local={shellId,solid:{opaque:volume}};
  const archive: ExactBox = version===2
    ? {version,unit:"m",body:{local,placement:{origin:[100,200,0],xAxis:[1,0,0],yAxis:[0,1,0],zAxis:[0,0,1]}}}
    : {version,unit:"m",body:local};
  return {archive,shellId,volume,triangleFaceIds:Array(12).fill(shellId+"/face/z+")};
}
const mesh=(id:string,layer="Default")=>({...makeBox(1,2,3,{x:0,y:0,z:1.5}),id,name:id,layer});
function project(...owners: ExactOwner[]): OpenRhinoProjectFile {
  return JSON.parse(serializeOpenRhinoProjectStrict({
    meshes:owners.map(o=>mesh(o.shellId,o.shellId+"-layer")),exactBodies:owners.map(o=>o.archive)
  }));
}

it.each([1,2,3,4] as const)("keeps body version %s under single v3, multiple v4",version=>{
  const a=owner("a",version),b=owner("b",version);
  for (const [items,schema] of [[[a],3],[[a,b],4]] as const) {
    const file=project(...items);
    expect(file.schemaVersion).toBe(schema);
    const decoded=deserializeOpenRhinoProject(JSON.stringify(file));
    if (!decoded.ok) throw Error(decoded.error);
    expect(decoded.project.exactBodies).toEqual(items.map(o=>o.archive));
    expect(JSON.parse(serializeOpenRhinoProject(decoded.project)).schemaVersion).toBe(schema);
  }
});

it("rejects bad counts, aliases, duplicate IDs and stray geometry before sanitation",()=>{
  const both=project(owner("a"),owner("b",2)), single=project(owner("a"));
  const [a,b]=both.meshes;
  for(const invalid of [
    {...both,schemaVersion:3},{...single,schemaVersion:4},{...both,schemaVersion:"4"},
    {...both,exactBodies:undefined},{...both,exactBodies:[...single.exactBodies!,...single.exactBodies!]},
    {...both,meshes:[a,a]},{...both,meshes:[a,mesh("other")]},{...both,meshes:[a]},
    {...both,meshes:[a,b,mesh("extra")]},{...both,meshes:[a,b,null]},
    {...both,meshes:[a,{...b,bakeSource:{}}]},{...both,curves:[null]},
    {...both,exactBodies:[both.exactBodies![0],{...both.exactBodies![1],placement:{}}]},
  ]) {
    expect(deserializeOpenRhinoProject(JSON.stringify(invalid)).ok).toBe(false);
    expect(()=>serializeOpenRhinoProject(invalid as OpenRhinoProjectFile)).toThrow();
  }
});

it.each([1,2] as const)("preserves immutable ownership and undo for sibling version %s",version=>{
  const b=owner("b",version);
  const one=ExactDocumentRegistry.from([owner("a")]), before=one.withAdded(b);
  const sibling=before.get("b")!;
  expect(one.get("b")).toBeUndefined();
  b.triangleFaceIds[0]="mutation";
  expect(sibling.triangleFaceIds[0]).not.toBe("mutation");
  expect(Object.isFrozen(sibling.archive.body)).toBe(true);
  if(version===2) expect(Object.isFrozen(before.origins.get("b"))).toBe(true);
  expect(()=>before.withAdded(b)).toThrow();
  expect(()=>before.withReplaced("a",b)).toThrow();
  expect(()=>before.withReplaced("a",owner("a",3))).toThrow();
  expect(()=>before.withReplaced("c",owner("c"))).toThrow();
  const history=new DocumentHistory<ExactDocumentRegistry>();
  let live=before;
  const read=()=>live, set=(next:ExactDocumentRegistry)=>{live=next;};
  history.commit(read,()=>set(live.withReplaced("a",owner("a",1,12))));
  const after=live;
  expect(after.get("a")!.volume).toBe(12);
  expect(before.get("a")!.volume).toBe(6);
  expect(after.get("b")).toBe(sibling);
  history.undo(read,set); expect(live).toBe(before);
  history.redo(read,set); expect(live).toBe(after);
  expect(live.get("b")).toBe(sibling);
});

it("matches layers by ID and discards every saved triangle cache",async()=>{
  const file=project(owner("a"),owner("b",2));
  file.meshes.reverse();
  file.meshes[0]!.positions[0]![0]=999;
  const saved=structuredClone(file);
  const result=await restoreExactDocument(file,async(archive,layer)=>{
    const id=archive.version===2?"b":"a";
    return {owner:owner(id,archive.version),mesh:mesh(id,layer)};
  });
  expect(result.meshes).toEqual([mesh("a","a-layer"),mesh("b","b-layer")]);
  expect(result.registry.archives()).toEqual(saved.exactBodies);
  expect(file).toEqual(saved);
});

it("publishes nothing on a rejected second body, mismatched result or supersession",async()=>{
  const file=project(owner("a"),owner("b",2)), saved=structuredClone(file);
  const publish=vi.fn();
  for(const failure of ["kernel","owner","mesh","stale"]) {
    let calls=0;
    await expect(restoreExactDocument(file,async()=>{
      if (++calls===1) return {owner:owner("a"),mesh:mesh("a")};
      if (failure==="kernel") throw Error("invalid body");
      return {owner:owner(failure==="owner"?"a":"b",2),mesh:mesh(failure==="mesh"?"a":"b")};
    },()=>failure!=="stale" || !calls).then(publish)).rejects.toThrow();
    expect(calls).toBe(failure==="stale"?1:2);
    expect(file).toEqual(saved);
    expect(publish).not.toHaveBeenCalled();
  }
});

it("preflights every ID and read budget before starting the first kernel call",async()=>{
  const file=project(owner("a"),owner("b",3)), read=vi.fn();
  const huge=owner("b",3);
  huge.archive.body={shellId:"b",solid:"界".repeat(350000)};
  await expect(restoreExactDocument({...file,exactBodies:[owner("a").archive,huge.archive]},read)).rejects.toThrow("1024 KiB");
  const large=owner("b");
  large.archive.body={shellId:"b",solid:"界".repeat(44000)};
  await expect(restoreExactDocument({...file,exactBodies:[owner("a").archive,large.archive]},read)).rejects.toThrow("128 KiB");
  const payload="x".repeat(990000);
  const many=Array.from({length:17},(_,i)=>({version:3 as const,unit:"m" as const,body:{shellId:"id"+i,solid:{payload}}}));
  const oversized={...file,exactBodies:many,meshes:many.map(entry=>mesh(entry.body.shellId))};
  await expect(restoreExactDocument(oversized,read)).rejects.toThrow("16 MiB");
  await expect(restoreExactDocument({...file,exactBodies:Array(65).fill(many[0])},read)).rejects.toThrow("64");
  await expect(restoreExactDocument({...file,exactBodies:[owner("a").archive,owner("bad/id").archive]},read)).rejects.toThrow("envelope");
  expect(read).not.toHaveBeenCalled();
});

it("retains neighbour anchors but updates the translated body's far placement",()=>{
  const canonical=(id:string,x:number)=>({
    shellId:id,triangleFaceIds:["top"],volume:1,
    archive:{version:"canonical" as const,body:{
      format:"tomo.brep/1",shell:{id},placement:{origin:{x,y:-4e7,z:2}},
    } as import("../../api/canonicalKernel").CanonicalBody},
  });
  const before=ExactDocumentRegistry.from([canonical("a",1e8),canonical("b",15)]);
  const after=before.withReplaced("a",canonical("a",1e8+.125));
  expect(after.origins.get("b")).toBe(before.origins.get("b"));
  expect(Object.isFrozen(after.origins.get("b"))).toBe(true);
  expect(before.origins.get("a")).toEqual([1e8,-4e7,2]);
  expect(after.origins.get("a")).toEqual([1e8+.125,-4e7,2]);
});
