import { describe,expect,it,vi } from "vitest";
import type { CanonicalBody } from "../../api/canonicalKernel";
import boxWitness from "../../api/canonicalBoxSideWitness.json";
import piercedWitness from "./exactFaceSupportPiercedWitness.json";
import type { SubObjectSelection } from "../../types/blueprint";
import { makeBox } from "../../core/geometry/meshBuilders";
import { serializeTomo3DProject,serializeTomo3DProjectStrict,deserializeTomo3DProject,type Tomo3DProjectFile } from "../../core/projectIO";
import { DocumentHistory } from "../documentHistory";
import { classifyExactFaceSupport } from "./exactFaceSupport";
import { ExactDocumentRegistry,restoreExactDocument } from "./exactDocument";
import type { ExactBox,ExactOwner as PrismOwner } from "./canonicalArchive";
import type { DocumentOwner as CanonicalOwner } from "./canonicalArchive";

import { defaultArchProps } from "../../rhino/arch";
import { DocumentStore } from "../documentStore";
import { WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE,normalizeCPlane } from "../../viewport/cplane";
import { stageExactDelete,type ExactDeleteScope } from "./exactDelete";
import { runExactWorldFront } from "./exactWorldFront";

function canonicalOwner(graph:CanonicalBody,volume:number,triangleFaceIds:string[]):CanonicalOwner {
  return {archive:{version:"canonical",body:graph},shellId:graph.shell.id,volume,triangleFaceIds};
}

// Opaque test bodies stand in for already accepted kernel results. The read
// double below exercises publication and ID matching, not B-Rep validation.
function owner(shellId:string,version:ExactBox["version"]=1,volume=6): PrismOwner {
  const local={shellId,solid:{opaque:volume}};
  const archive: ExactBox = version===2
    ? {version,unit:"m",body:{local,placement:{origin:[100,200,0],xAxis:[1,0,0],yAxis:[0,1,0],zAxis:[0,0,1]}}}
    : {version,unit:"m",body:local};
  return {archive,shellId,volume,triangleFaceIds:Array(12).fill(shellId+"/face/z+")};
}
const mesh=(id:string,layer="Default")=>({...makeBox(1,2,3,{x:0,y:0,z:1.5}),id,name:id,layer});
function project(...owners: PrismOwner[]): Tomo3DProjectFile {
  return JSON.parse(serializeTomo3DProjectStrict({
    meshes:owners.map(o=>mesh(o.shellId,o.shellId+"-layer")),exactBodies:owners.map(o=>o.archive)
  }));
}


describe('v1 exact document ownership, publication and anchors',()=>{
  it.each([1,2,3,4] as const)("keeps body version %s under single v3, multiple v4",version=>{
    const a=owner("a",version),b=owner("b",version);
    for (const [items,schema] of [[[a],3],[[a,b],4]] as const) {
      const file=project(...items);
      expect(file.schemaVersion).toBe(schema);
      const decoded=deserializeTomo3DProject(JSON.stringify(file));
      if (!decoded.ok) throw Error(decoded.error);
      expect(decoded.project.exactBodies).toEqual(items.map(o=>o.archive));
      expect(JSON.parse(serializeTomo3DProject(decoded.project)).schemaVersion).toBe(schema);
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
      expect(deserializeTomo3DProject(JSON.stringify(invalid)).ok).toBe(false);
      expect(()=>serializeTomo3DProject(invalid as Tomo3DProjectFile)).toThrow();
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
    const canonical=(id:string,x:number)=>canonicalOwner({
      format:"tomo.brep/1",shell:{id},placement:{origin:{x,y:-4e7,z:2}},
    } as CanonicalBody,1,["top"]);
    const before=ExactDocumentRegistry.from([canonical("a",1e8),canonical("b",15)]);
    const after=before.withReplaced("a",canonical("a",1e8+.125));
    expect(after.origins.get("b")).toBe(before.origins.get("b"));
    expect(Object.isFrozen(after.origins.get("b"))).toBe(true);
    expect(before.origins.get("a")).toEqual([1e8,-4e7,2]);
    expect(after.origins.get("a")).toEqual([1e8+.125,-4e7,2]);
  });
});

describe('certified world-plane face ownership from real Rust witnesses',()=>{
  // Exact #657 Rust receipts: local X -> world Y, local Y -> world Z, and local Z -> world X.
  const body=boxWitness.before as unknown as CanonicalBody;
  const faces=boxWitness.samples[0]!.reply.triangleFaceIds;
  const ownerOf=(graph:CanonicalBody,triangleFaceIds:string[])=>canonicalOwner(graph,144,triangleFaceIds);
  const owner=ownerOf(body,faces);
  function picked(target:CanonicalOwner,faceId:string,normal:readonly [number,number,number]):SubObjectSelection {
    return {kind:"face",meshId:target.shellId,triangleIndices:target.triangleFaceIds.flatMap((id,i)=>id===faceId?[i]:[]),
      normal:[...normal],centroid:[0,0,0],vertexIndices:[],area:1};
  }

  it.each([
    ["unchanged-opaque-panel-id",0,true,[0,1,0]],
    ["transport-box/face/x-",0,false,[0,-1,0]],
    ["transport-box/face/y+",1,true,[0,0,1]],
    ["transport-box/face/y-",1,false,[0,0,-1]],
    ["transport-box/face/z+",2,true,[1,0,0]],
    ["transport-box/face/z-",2,false,[-1,0,0]],
  ] as const)("classifies the exact support of %s, independent of table order",(faceId,axis,upper,normal)=>{
    const reordered=structuredClone(body);
    for (const table of [reordered.vertices,reordered.edges,reordered.coedges,reordered.loops,reordered.faces]) table.reverse();
    const exact=ownerOf(reordered,faces), original=structuredClone(exact);
    expect(classifyExactFaceSupport(exact,picked(exact,faceId,normal))).toEqual({faceId,axis,upper});
    expect(exact).toEqual(original);
  });

  it("rejects ambiguous triangulated picks or picks not owned by the same shell",()=>{
    const hit=picked(owner,"unchanged-opaque-panel-id",[0,1,0]);
    for (const wrong of [[],[0,hit.triangleIndices[0]!],[-1],[faces.length],[.5],[NaN]]) {
      expect(classifyExactFaceSupport(owner,{...hit,triangleIndices:wrong})).toBeUndefined();
    }
    expect(classifyExactFaceSupport(owner,{...hit,meshId:"neighbour"})).toBeUndefined();
    expect(classifyExactFaceSupport(owner,{...hit,kind:"edge"})).toBeUndefined();
    expect(classifyExactFaceSupport(owner,{...hit,controlComponent:{kind:"face",index:0}})).toBeUndefined();
    const bogus=ownerOf(body,["absent"]);
    expect(classifyExactFaceSupport(bogus,picked(bogus,"absent",[0,1,0]))).toBeUndefined();
  });

  it("rejects a wrong exterior normal and a top ID bound to the wrong support",()=>{
    const side="unchanged-opaque-panel-id", top=body.shell.topFace;
    expect(classifyExactFaceSupport(owner,picked(owner,side,[1,0,0]))).toBeUndefined();
    expect(classifyExactFaceSupport(owner,picked(owner,side,[0,-1,0]))).toBeUndefined();
    const wrongTop=ownerOf({...body,shell:{...body.shell,topFace:side}},faces);
    expect(classifyExactFaceSupport(wrongTop,picked(wrongTop,top,[1,0,0]))).toBeUndefined();
    expect(classifyExactFaceSupport(wrongTop,picked(wrongTop,side,[0,1,0]))).toBeUndefined();
  });

  it("rejects edited graph references, trapezoids, and genuine pierced geometry",()=>{
    const broken=structuredClone(body);
    broken.coedges[0]!.next=broken.coedges[0]!.id;
    expect(classifyExactFaceSupport(ownerOf(broken,faces),picked(owner,body.shell.topFace,[1,0,0]))).toBeUndefined();
    const trapezoid=boxWitness.nonBox as unknown as CanonicalBody;
    const wall=trapezoid.faces.find(f=>f.id.includes("/wall/"))!.id;
    const trapezoidOwner=ownerOf(trapezoid,[wall]);
    expect(classifyExactFaceSupport(trapezoidOwner,picked(trapezoidOwner,wall,[0,0,-1]))).toBeUndefined();
    const piercedBody=piercedWitness.body as unknown as CanonicalBody;
    const pierced=ownerOf(piercedBody,piercedWitness.triangleFaceIds);
    expect(piercedBody.loops.some(r=>r.inner)).toBe(true);
    expect(classifyExactFaceSupport(pierced,picked(pierced,piercedBody.shell.topFace,[0,0,1]))).toBeUndefined();
    const outerWall=piercedBody.faces.find(f=>f.id.includes("/wall/"))!.id;
    const hit=picked(pierced,outerWall,[0,-1,0]);
    expect(hit.triangleIndices.length).toBeGreaterThan(0);
    expect(classifyExactFaceSupport(pierced,hit)).toBeUndefined();
  });
});

describe('exact archive selections: Delete',()=>{
  const registry=ExactDocumentRegistry.from([owner("b"),owner("a")]);
  const [a,b]=[mesh("a","a"),mesh("b","b")];
  const scene: ExactDeleteScope={
    session:{},revision:2,mixed:false,selectedMeshIds:["a","b"],sceneMeshes:[a!,b!],blocked:new Set(),
    layers:["a","b"].map(name=>({name,color:[1,2,3]})),groups:[],instances:[],history:new Map(),previews:[],
    archPropsMap:{},
  };
  const invalid:Record<string,Partial<ExactDeleteScope>>={
    empty:{selectedMeshIds:[]},duplicate:{selectedMeshIds:["a","a"]},unknown:{selectedMeshIds:["a","z"]},
    componentOrMixed:{mixed:true},hiddenOrLockedOne:{blocked:new Set(["b"])},
    lockedLayer:{layers:[scene.layers[0]!,{...scene.layers[1]!,layerLocked:{meshIds:[],curveIds:[]}}]},
    hiddenLayer:{layers:[scene.layers[0]!,{...scene.layers[1]!,layerHidden:{meshIds:[],curveIds:[]}}]},
    missingLayer:{layers:scene.layers.slice(0,1)},preview:{previews:[a!]},
    unownedSibling:{selectedMeshIds:["a"],sceneMeshes:[a!,b!,{...b!,id:"ordinary"}]},
    unselectedCollision:{selectedMeshIds:["a"],sceneMeshes:[a!,b!,{...b!}]},
    orphan:{sceneMeshes:[a!]},duplicateCache:{sceneMeshes:[a!,a!]},wrongOwner:{sceneMeshes:[a!,{...b!,id:"other"}]},
    linked:{history:new Map([["b","a"]])},instance:{instances:[{objectIds:["a"]}]},group:{groups:[{ids:["b"]}]},
  };
  it.each(Object.entries(invalid))("refuses entire selection: %s",(_,patch)=>{
    expect(stageExactDelete(registry,{...scene,...patch})).toBeNull();
    expect(registry.size).toBe(2);
  });

  it("deletes in one step, retaining the locked sibling and dropping only deleted metadata",()=>{
    const archPropsMap={a:defaultArchProps(a),b:defaultArchProps(b)};
    const result=stageExactDelete(registry,{...scene,selectedMeshIds:["b"],blocked:new Set(["a"]),archPropsMap})!;
    expect(result.exactRegistry?.get("a")).toBe(registry.get("a"));
    expect(result.exactRegistry?.get("b")).toBeUndefined();
    expect(result.sceneMeshes).toHaveLength(1);
    expect(result.sceneMeshes[0]).toBe(a);
    expect(result.archPropsMap).toEqual({a:archPropsMap.a});
    expect(archPropsMap.b).toBeDefined();
    expect(result.selectedMeshIds).toEqual([]);
    expect(stageExactDelete(result.exactRegistry!,{...scene,sceneMeshes:[a!],selectedMeshIds:["a"]})!.exactRegistry).toBeNull();
  });

  it("whole-batch removal ends exact mode and one undo restores the same immutable owners",()=>{
    const history=new DocumentHistory<ExactDocumentRegistry|null>();
    let current:ExactDocumentRegistry|null=registry;
    const read=()=>current, restore=(next:typeof current|null)=>{current=next;};
    const patch=stageExactDelete(registry,scene)!;
    history.commit(read,()=>restore(patch.exactRegistry));
    expect(current).toBeNull();
    expect(patch.sceneMeshes).toEqual([]);
    history.undo(read,restore);
    expect(current).toBe(registry);
    expect(history.undo(read,restore)).toBe(false);
    history.redo(read,restore);
    expect(current).toBeNull();
  });

  const importedCanonical=(id:string)=>canonicalOwner({
    format:"tomo.brep/1",shell:{id},placement:{origin:{x:1e8,y:2,z:-4e7}},
  } as CanonicalBody,6,owner(id).triangleFaceIds);

  it("mixed imported deletion removes only the exact owner, never tombstones ordinary caches",()=>{
    const ordinary={...b!,id:"ordinary"};
    const mixed=ExactDocumentRegistry.fromMixed([importedCanonical("b"),importedCanonical("a")]);
    const scope={...scene,sceneMeshes:[ordinary!,a!,b!],selectedMeshIds:["a"]};
    const result=stageExactDelete(mixed,scope)!;
    expect(result.exactRegistry?.get("a")).toBeUndefined();
    expect(result.exactRegistry?.get("b")).toBe(mixed.get("b"));
    expect(result.sceneMeshes[0]).toBe(ordinary);
    expect(result.sceneMeshes[1]).toBe(b);
    expect(mixed.get("a")).toBeDefined();
    for (const patch of [
      {selectedMeshIds:["ordinary"]},{selectedMeshIds:["a","ordinary"]},{selectedMeshIds:["a","b"]},
      {sceneMeshes:[ordinary!,a!]},{sceneMeshes:[ordinary!,ordinary!,a!,b!]},
      {sceneMeshes:[ordinary!,a!,{...b!,indices:b!.indices.slice(3)}]},
      {layers:[...scene.layers,scene.layers[0]!]},{blocked:new Set(["a"])},
    ]) expect(stageExactDelete(mixed,{...scope,...patch})).toBeNull();
  });
});

describe('exact archive selections: World Front',()=>{
  it("will not touch an exact preview or plane while submission is in flight",()=>{
    const cancel=vi.fn(),apply=vi.fn();
    expect(runExactWorldFront(()=>true,cancel,apply)).toBe(false);
    expect(cancel).not.toHaveBeenCalled();
    expect(apply).not.toHaveBeenCalled();
  });
  it("invalidates the preview before checkpoint, keeps selection and uses one Undo",()=>{
    let cplane=WORLD_TOP_CPLANE,live=true;
    const registry=ExactDocumentRegistry.from([owner("profile",2)]);
    const selection=[registry.get("profile")!.shellId],read=()=>({cplane,selection});
    const store=new DocumentStore<ReturnType<typeof read>>(),before=store.getSnapshot();
    expect(runExactWorldFront(()=>false,()=>{live=false;},()=>{
      expect(live).toBe(false);store.checkpoint(read);cplane=normalizeCPlane(WORLD_FRONT_CPLANE);
    })).toBe(true);
    expect(cplane.name).toBe("World Front");
    expect(read().selection).toBe(selection);
    expect(store.getSnapshot()).toBe(before);
    expect(store.undo(read,r=>{cplane=r.cplane;expect(r.selection).toEqual(selection);})).toBe(true);
    expect(cplane).toEqual(WORLD_TOP_CPLANE);
    expect(store.undo(read,()=>{})).toBe(false);
  });
});
