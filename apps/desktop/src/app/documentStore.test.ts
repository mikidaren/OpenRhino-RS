import {expect,it,vi} from "vitest";
import {makeBox} from "../core/geometry/meshBuilders";
import {DocumentStore,type DocumentUndoScope} from "./documentStore";
import {stageOrdinaryMove} from "./ordinaryMove";
import {createOpenGate} from "./projectOpen";
import {ExactDocumentRegistry} from "./rhino/exactDocument";
import type {ExactOwner} from "./rhino/prismArchive";

// Identity fixtures only. The production smoke exercises Rust geometry.
const mesh=(id:string,z=1)=>({...makeBox(2,3,z,{x:0,y:0,z:z/2}),id,layer:"Default"});
const owner=(shellId:string,z=1):ExactOwner=>({shellId,volume:6*z,triangleFaceIds:Array(12).fill(shellId+"/face/z+"),
  archive:{version:1,unit:"m",body:{shellId,solid:{opaque:z}}}});
const pair=()=>({exactRegistry:ExactDocumentRegistry.from([owner("a"),owner("b")]),
  sceneMeshes:[mesh("b"),mesh("a")],sceneCurves:[]});
const read=()=>0, noop=()=>{};

it("retains the scope from the travelled frame when Bake shares a history stack with legacy edits",()=>{
  const store=new DocumentStore<string>();
  let graph="at bake";
  const capture=()=>graph;
  const restore=vi.fn((extra:string,scope:DocumentUndoScope)=>{
    if(scope==="full") graph=extra;
  });
  const baked={sceneMeshes:[mesh("baked")],sceneCurves:[],selectedMeshIds:["baked"],selectedCurveIds:[]};
  expect(store.commit(baked,capture,noop,"record","bake-scene")).toBe(true);
  graph="independent edit";
  expect(store.commit({},capture,()=>{graph="imported graph";})).toBe(true);
  expect(store.undo(capture,restore)).toBe(true);
  expect(graph).toBe("independent edit");
  expect(store.undo(capture,restore)).toBe(true);
  expect(graph).toBe("independent edit");
  expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
  expect(store.redo(capture,restore)).toBe(true);
  expect(graph).toBe("independent edit");
  expect(store.getSnapshot().sceneMeshes.map(x=>x.id)).toEqual(["baked"]);
  expect(store.redo(capture,restore)).toBe(true);
  expect(graph).toBe("imported graph");
  expect(restore.mock.calls.map(x=>x[1])).toEqual(["full","bake-scene","bake-scene","full"]);
});

it("does not accept wider Bake patches or consume scoped history on a failed commit or restore",()=>{
  const store=new DocumentStore<number>();
  const baked={sceneMeshes:[mesh("baked")],sceneCurves:[],selectedMeshIds:["baked"],selectedCurveIds:[]};
  const reject=()=>{throw Error("publication blocked");};
  expect(store.commit({...baked,lockedMeshIds:[]},read,noop,"record","bake-scene")).toBe(false);
  expect(store.commit(baked,read,noop,"update","bake-scene")).toBe(false);
  expect(()=>store.commit(baked,read,reject,"record","bake-scene")).toThrow("publication blocked");
  expect(store.hasHistory).toBe(false);
  expect(store.commit(baked,read,noop,"record","bake-scene")).toBe(true);
  const {revision,marker}=store;
  expect(()=>store.undo(read,reject)).toThrow("publication blocked");
  expect([store.revision,store.marker]).toEqual([revision,marker]);
  expect(store.getSnapshot().sceneMeshes.map(x=>x.id)).toEqual(["baked"]);
  const restore=vi.fn();
  expect(store.undo(read,restore)).toBe(true);
  expect(store.redo(read,restore)).toBe(true);
  expect(restore.mock.calls.map(x=>x[1])).toEqual(["bake-scene","bake-scene"]);
});

it("publishes each registry/cache pair with one revision, including synchronous history travel",()=>{
  const store=new DocumentStore<number>();
  const {sceneMeshesRef,exactRegistry}=store.refs;
  const observed:number[]=[];
  const off=store.subscribe(()=>{
    observed.push(store.revision);
    expect(exactRegistry.current).toBe(store.getSnapshot().exactRegistry);
    expect(sceneMeshesRef.current).toBe(store.getSnapshot().sceneMeshes);
    expect(exactRegistry.current?.size).toBe(sceneMeshesRef.current.length);
  });
  const a=pair(), b=a.sceneMeshes[0]!;
  store.commit(a,read,noop,"replace");
  const before=store.getSnapshot();
  const changed=a.exactRegistry.withReplaced("a",owner("a",2));
  store.commit({exactRegistry:changed,sceneMeshes:[b,mesh("a",2)]},read,noop);
  const after=store.getSnapshot();
  expect(Object.isFrozen(after.sceneMeshes[1]!.positions[0])).toBe(true);
  expect(after.sceneMeshes[0]).toBe(b);
  expect(after.exactRegistry?.get("b")).toBe(before.exactRegistry?.get("b"));
  store.undo(read,noop);
  expect(store.getSnapshot()).toBe(before);
  store.redo(read,noop);
  expect(store.getSnapshot()).toBe(after);
  off();
  expect(observed).toEqual([1,2,3,4]);
});

it("rejects cache-only writes, orphaned or duplicate members, stale cache, demotion and failed publication",()=>{
  const store=new DocumentStore<number>(), a=pair(), publish=vi.fn();
  store.commit(a,read,noop);
  const before=store.getSnapshot(), {revision,marker}=store;
  expect(store.updateLegacy({sceneMeshes:[]},read)).toBe(false);
  expect(store.commit({sceneMeshes:[]},read,publish)).toBe(false);
  const changed=a.exactRegistry.withReplaced("a",owner("a",2));
  for(const invalid of [
    {exactRegistry:changed},{...a,exactRegistry:changed},{...a,exactRegistry:null},
    {...a,sceneMeshes:[mesh("a")]},{...a,sceneMeshes:[mesh("b"),mesh("b")]},
    {...a,sceneMeshes:[mesh("other"),mesh("a")]},{...a,sceneMeshes:[mesh("b"),mesh("a",2)]},
  ]) expect(()=>store.commit(invalid,read,publish)).toThrow();
  expect(publish).not.toHaveBeenCalled();
  const fail=()=>{throw Error("blocked");};
  expect(()=>store.commit({exactRegistry:null,sceneMeshes:[]},read,fail)).toThrow("blocked");
  expect(()=>store.undo(read,fail)).toThrow("blocked");
  expect(store.getSnapshot()).toBe(before);
  expect([store.revision,store.marker]).toEqual([revision,marker]);
  expect(store.undo(read,noop)).toBe(true);
  expect(store.getSnapshot().exactRegistry).toBeNull();
});

it("legacy live updates invalidate an Open without per-frame history; replace clears history and rotates session",()=>{
  const store=new DocumentStore<number>(), graph={};
  const begin=createOpenGate(()=>({session:store.session,revision:store.revision,graph}));
  const session=store.session;
  const original=JSON.parse(JSON.stringify(mesh("a"))); // persisted mesh, including JSON -0 normalization
  store.commit({sceneMeshes:[original]},read,noop);
  store.checkpoint(read);
  const ticket=begin(), capture=vi.fn(read);
  store.updateLegacy({sceneMeshes:[mesh("a",2)]},capture);
  store.updateLegacy({sceneMeshes:[mesh("a",3)]},capture);
  expect(capture).not.toHaveBeenCalled();
  expect(ticket.unchanged()).toBe(false);
  store.undo(read,noop);
  expect(store.getSnapshot().sceneMeshes).toEqual([original]);
  expect(store.getSnapshot().sceneMeshes[0]).not.toBe(original);
  store.commit(pair(),read,noop,"replace");
  expect(store.session).not.toBe(session);
  expect(store.hasHistory).toBe(false);
  expect(store.redo(read,noop)).toBe(false);
});

it("last delete returns to ordinary mode; undo restores authority, no transient patch keys enter history",()=>{
  const store=new DocumentStore<number>();
  const input={...pair(),runtimeLease:"not saved"};
  store.commit(input,read,noop);
  const before=store.getSnapshot();
  store.commit({exactRegistry:null,sceneMeshes:[]},read,noop);
  expect(store.getSnapshot().exactRegistry).toBeNull();
  store.undo(read,noop);
  expect(store.getSnapshot()).toBe(before);
  expect(store.getSnapshot()).not.toHaveProperty("runtimeLease");
  store.commit({lockedMeshIds:["a"]},read,noop);
  expect(store.redo(read,noop)).toBe(false);
});

it("publishes imported geometry with visibility in the same subscriber snapshot and restores it on history travel",()=>{
  const store=new DocumentStore<number>();
  const frames: unknown[]=[];
  store.subscribe(()=>{
    const {sceneMeshes,hiddenMeshIds,hiddenCurveIds,deletedMeshIds}=store.getSnapshot();
    frames.push([sceneMeshes.map(m=>m.id),hiddenMeshIds,hiddenCurveIds,deletedMeshIds]);
  });
  store.commit({exactRegistry:null, sceneMeshes:[mesh("visible"),mesh("hidden")], sceneCurves:[],
    hiddenMeshIds:["hidden"],hiddenCurveIds:["reference"],deletedMeshIds:["deleted"]},read,noop,"replace");
  store.commit({hiddenMeshIds:["visible"]},read,noop);
  store.undo(read,noop);
  store.redo(read,noop);
  expect(frames).toEqual([
    [["visible","hidden"],["hidden"],["reference"],["deleted"]],
    [["visible","hidden"],["visible"],["reference"],["deleted"]],
    [["visible","hidden"],["hidden"],["reference"],["deleted"]],
    [["visible","hidden"],["visible"],["reference"],["deleted"]],
  ]);
  store.commit({exactRegistry:null,sceneMeshes:[],sceneCurves:[]},read,noop,"replace");
  expect(store.getSnapshot()).toMatchObject({hiddenMeshIds:[],hiddenCurveIds:[],deletedMeshIds:[]});
});

function mixedFixture() {
  const exactCache=mesh("precise");
  const owner:Parameters<typeof ExactDocumentRegistry.from>[0][number]={
    shellId:"precise",volume:6,triangleFaceIds:Array(12).fill("top"),
    archive:{version:"canonical",body:{
      format:"tomo.brep/1",shell:{id:"precise",topFace:"top",faces:["top"]},
      placement:{origin:{x:0,y:0,z:0},normal:{x:0,y:0,z:1},
        x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0}},
      vertices:[],edges:[],coedges:[],loops:[],faces:[],
    }},
  };
  const ordinary=mesh("legacy");
  const line={id:"drawing",kind:"Line" as const,closed:false,points:[{x:1,y:2,z:0},{x:4,y:2,z:0}]};
  const store=new DocumentStore<number>();
  store.commit({exactRegistry:null,sceneMeshes:[ordinary],sceneCurves:[line]},read,noop,"replace");
  const registry=ExactDocumentRegistry.fromMixed([owner]);
  expect(store.commit({exactRegistry:registry,sceneMeshes:[ordinary,exactCache]},read,noop)).toBe(true);
  return {store,ordinary,exactCache,line,registry};
}

it("detaches nested ordinary positions and indices in a mixed history without replacing the exact bindings",()=>{
  const {store,ordinary,exactCache,line,registry}=mixedFixture();
  const before=structuredClone(ordinary);
  const next=structuredClone(ordinary);
  next.positions[0]![0]+=1;
  next.indices[0]=next.indices[1]!;
  const nextExpected=structuredClone(next);
  const editedLine=structuredClone(line);
  editedLine.points[0]!.x+=1;
  const session=store.session;
  const owner=registry.get("precise");
  const revisions=[store.revision];
  expect(store.commit({sceneMeshes:[next,exactCache],sceneCurves:[editedLine]},read,noop)).toBe(true);
  revisions.push(store.revision);
  // These aliases survived from a legacy mutable tool after the history capture.
  ordinary.positions[0]![0]+=100;
  ordinary.indices[0]=99;
  line.points[0]!.x+=100;
  expect(store.undo(read,noop)).toBe(true);
  revisions.push(store.revision);
  const undo=store.getSnapshot();
  expect(undo.sceneMeshes[0]!.positions).toEqual(before.positions);
  expect(undo.sceneMeshes[0]!.indices).toEqual(before.indices);
  expect(undo.sceneCurves[0]!.points[0]!.x).toBe(1);
  expect(undo.sceneMeshes[1]).toBe(exactCache);
  expect(undo.exactRegistry?.get("precise")).toBe(owner);
  expect(Object.isFrozen(exactCache.positions[0])).toBe(true);

  next.positions[0]![0]+=100;
  next.indices[0]=77;
  editedLine.points[0]!.x+=100;
  expect(store.redo(read,noop)).toBe(true);
  revisions.push(store.revision);
  expect(store.getSnapshot().sceneMeshes[0]!.positions).toEqual(nextExpected.positions);
  expect(store.getSnapshot().sceneMeshes[0]!.indices).toEqual(nextExpected.indices);
  expect(store.getSnapshot().sceneCurves[0]!.points[0]!.x).toBe(2);
  expect(store.getSnapshot().sceneMeshes[1]).toBe(exactCache);
  expect(store.getSnapshot().exactRegistry?.get("precise")).toBe(owner);
  expect(store.session).toBe(session);
  expect(revisions).toEqual([2,3,4,5]);
});

it("refuses an ordinary edit replacing a canonical cache or silently demoting it",()=>{
  const {store,ordinary,exactCache}=mixedFixture();
  const snapshot=store.getSnapshot(), {revision,marker}=store;
  const publish=vi.fn();
  expect(store.commit({sceneMeshes:[mesh("precise",2),ordinary]},read,publish)).toBe(false);
  expect(store.commit({sceneMeshes:[ordinary]},read,publish)).toBe(false);
  expect(store.commit({exactRegistry:null,sceneMeshes:[ordinary,exactCache]},read,publish)).toBe(false);
  expect(store.getSnapshot()).toBe(snapshot);
  expect([store.revision,store.marker]).toEqual([revision,marker]);
  expect(publish).not.toHaveBeenCalled();
});

it("records one bounded ordinary Move with preserved baked source and live graph across travel",()=>{
  const store=new DocumentStore<string>();
  let graph="before";
  const capture=()=>graph;
  const restore=vi.fn((extra:string,scope:DocumentUndoScope)=>{
    if(scope==="full") graph=extra;
  });
  const historical={nodeId:"original",portId:"mesh",itemIndex:0,revision:412,via:{nodeId:"out",portId:"mesh"}};
  // An ordinary mesh's serialized witness normalizes IEEE negative zero in normals.
  const form = JSON.parse(JSON.stringify({...mesh("box"),bakeSource:historical,metalness:0.3})) as ReturnType<typeof mesh>;
  const line={id:"line",kind:"Line" as const,closed:false,bakeSource:historical,layer:"Default",
    points:[{x:0,y:0,z:1},{x:3,y:1,z:2}]};
  const observedIds=["box","line"];
  expect(store.commit({sceneMeshes:[form],sceneCurves:[line]},capture,noop,"update")).toBe(true);
  const patch=stageOrdinaryMove([form],[line],observedIds,[2,0,0])!;
  expect(patch.sceneMeshes[0]).toMatchObject({id:"box",bakeSource:historical,metalness:0.3});
  expect(patch.sceneMeshes[0]!.normals).toBe(form.normals);
  expect(patch.sceneCurves[0]).toMatchObject({id:"line",bakeSource:historical,points:[{x:2,y:0,z:1},{x:5,y:1,z:2}]});
  expect(stageOrdinaryMove([form],[line],["box","stale"],[2,0,0])).toBeNull();
  expect(stageOrdinaryMove([form],[line],observedIds,[0,0,0])).toBeNull();
  let getterRuns=0;
  const broken={...form};
  Object.defineProperty(broken,"bakeSource",{get(){getterRuns++;return historical;}});
  expect(stageOrdinaryMove([broken],[line],observedIds,[2,0,0])).toBeNull();
  expect(getterRuns).toBe(0);
  expect(store.commit({...patch,activeLayer:"other"},capture,noop,"record","model-move")).toBe(false);
  expect(store.hasHistory).toBe(false);
  expect(store.commit(patch,capture,noop,"record","model-move")).toBe(true);
  graph="after first edit";
  expect(store.undo(capture,restore)).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toEqual([form]);
  expect(store.getSnapshot().sceneCurves).toEqual([line]);
  expect(store.undo(capture,restore)).toBe(false);
  expect(graph).toBe("after first edit");
  graph="after second edit";
  expect(store.redo(capture,restore)).toBe(true);
  expect(graph).toBe("after second edit");
  expect(store.getSnapshot().sceneMeshes).toEqual(patch.sceneMeshes);
  expect(store.getSnapshot().sceneCurves).toEqual(patch.sceneCurves);
  expect(restore.mock.calls.map(call=>call[1])).toEqual(["model-move","model-move"]);
});
