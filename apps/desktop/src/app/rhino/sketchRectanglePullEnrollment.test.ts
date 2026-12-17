import {expect,it,vi} from "vitest";
import type {CanonicalReply} from "../../api/canonicalKernel";
import {extractCoplanarFaceRegion} from "../../rhino/arch";
import type {TriMeshData,Vec3} from "../../types/blueprint";
import {WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE} from "../../viewport/cplane";
import {DocumentStore} from "../documentStore";
import {captureFacePick,editableFaceSource} from "./pushPullEdit";
import {armSketchPushPull,type SketchPullScope} from "./sketchPushPull";
import {createSketchRectangleCPlaneRef} from "./sketchRectanglePlaneBirth";
import {createSketchRectanglePullEnrollment} from "./sketchRectanglePullEnrollment";
import witness from "./sketchRectangleExactPullWitness.json";

const range=[1.0156880073683823,5.0171280156867155,.015688933341138522,3.017127714868593] as const;
const [a,b,c,d]=range;
const corners:Vec3[]=[{x:a,y:c,z:0},{x:b,y:c,z:0},{x:b,y:d,z:0},{x:a,y:d,z:0}];
const native=witness as unknown as Extract<CanonicalReply,{ok:true}>;
const style={id:"ordinary",name:"Rectangle Face",layer:"Default",color:[180,180,180] as [number,number,number]};
const noop=()=>{};
function deferred<T>(){let resolve!:(value:T)=>void;const promise=new Promise<T>(r=>resolve=r);return {resolve,promise};}

function fixture(mode:"enrolled"|"ordinary"|"switchedBeforeTerminal"|"wrongDraftPlane"|"foreignBirth",answer?:Promise<CanonicalReply>,withNeighbor=false){
  const placement={hasAuthoringExtras:false,forbidWrite:true};
  const store=new DocumentStore<void>(), tracker=createSketchRectangleCPlaneRef(WORLD_TOP_CPLANE);
  const state:Omit<SketchPullScope,"session"|"revision">={profile:"sketchup",registry:null,busy:false,mode:"extrude",face:null,pick:undefined};
  let seq=0;
  const birth=mode==="ordinary"?undefined:tracker.begin(mode==="foreignBirth"?{}:store.session,
    mode==="wrongDraftPlane"?WORLD_FRONT_CPLANE:WORLD_TOP_CPLANE);
  if(mode==="switchedBeforeTerminal"){tracker.current=WORLD_FRONT_CPLANE;tracker.current=WORLD_TOP_CPLANE;}
  const neighbor=withNeighbor?store.createAuthoredRectangle(corners.map(p=>({...p,x:p.x+20})),
    {...style,id:"ordinary-neighbor"},()=>("rect"+seq++),noop,noop):undefined;
  const source=store.createAuthoredRectangle(corners,style,()=>("rect"+seq++),noop,noop,birth)!;
  const read=()=>({...state,session:store.session,revision:store.revision});
  const scene=()=>({...read(),meshes:store.getSnapshot().sceneMeshes,layers:[],hidden:[],locked:[],deleted:[],
    linked:false,selectedMeshIds:[],selectedCurveIds:[]});
  const pick=(mesh:TriMeshData=source)=>{
    state.face=extractCoplanarFaceRegion(mesh,0)!;
    state.pick=captureFacePick(state.face,scene);
    expect(state.face?.normal).toEqual([0,0,1]);
  };
  const solve=vi.fn(async()=>answer??native);
  const commit=vi.fn(patch=>store.commit(patch,noop,noop));
  const allocateShell=vi.fn(()=>native.body.shell.id);
  const enroll=createSketchRectanglePullEnrollment({
    read:({source,face})=>({scene:store.getSnapshot(),session:store.session,revision:store.revision,
      marker:store.marker,ticket:store.authoredRectangle(source),plane:tracker.read(),
      pick:face,normal:face.normal,hasAuthoringExtras:placement.hasAuthoringExtras,writable:!placement.hasAuthoringExtras||!placement.forbidWrite}),
    allocateShell,solve,commit,
  });
  const old=vi.fn((edit,distance,extrude)=>{
    const mesh=edit.confirm(distance,editableFaceSource(source.id,scene()),state.face,extrude);
    const meshes=store.getSnapshot().sceneMeshes.map(candidate=>candidate===source?mesh:candidate);
    return store.commit({sceneMeshes:meshes},noop,noop);
  });
  const arm=()=>armSketchPushPull(read,old,enroll)!;
  return {store,tracker,arm,source,neighbor,pick,solve,old,commit,state,allocateShell,placement};
}

it("enrolls a live Rectangle at its World Top draw terminal and transfers sole P ownership",async()=>{
  const f=fixture("enrolled");
  const birth=f.store.authoredRectangle(f.source)?.birth;
  expect(birth).toBeDefined();
  const before=f.store.getSnapshot(),marker=f.store.marker,t=f.arm();
  f.pick();
  expect(t.select(f.source)).toBe(false); // no legacy shortcut around enrollment
  const route=t.offerRectangleExact(f.source,()=>true);
  expect(route.kind).toBe("exact");
  expect(t.select(f.source)).toBe(false);
  expect(f.solve).not.toHaveBeenCalled();
  if(route.kind!=="exact")throw Error("No exact claim");
  const r=await route.lease.preview(.75);
  expect(f.store.getSnapshot()).toBe(before);
  expect(f.store.marker).toBe(marker);
  expect(await route.lease.confirm(r!)).toBe(false);
  expect(route.lease.markRendered(r!)).toBe(true);
  expect(await route.lease.confirm(r!)).toBe(true);
  expect(f.old).not.toHaveBeenCalled();
  expect(f.store.getSnapshot().sceneMeshes.map(m=>m.id)).toEqual(["su_exact"]);
  expect(f.store.undo(noop,noop)).toBe(true);
  expect(f.store.authoredRectangle(f.store.getSnapshot().sceneMeshes[0]!)?.birth).toBe(birth);
});

it("no enrollment, foreign session, other draw frame, and changed-reset before terminal stay ordinary",async()=>{
  for(const mode of ["ordinary","foreignBirth","wrongDraftPlane","switchedBeforeTerminal"] as const){
    const f=fixture(mode);
    expect(f.store.authoredRectangle(f.source)?.birth).toBeUndefined();
    const t=f.arm();f.pick();
    expect(t.offerRectangleExact(f.source,()=>true).kind).toBe("ordinary");
    expect(t.select(f.source)).toBe(true);
    expect(t.confirm(t.preview(.75))).toBe(true);
    expect(f.old).toHaveBeenCalledOnce();
    expect(f.solve).not.toHaveBeenCalled();
    expect(f.store.getSnapshot().sceneMeshes[0]!.id).toBe(f.source.id);
  }
});

it("an already-enrolled rectangle cannot reacquire its claim after CPlane changed then reset",()=>{
  const f=fixture("enrolled");
  const oldEpoch=f.tracker.read().epoch;
  f.tracker.current=structuredClone(WORLD_TOP_CPLANE); // geometry-only Undo may reapply the same frame
  expect(f.tracker.read().epoch).toBe(oldEpoch);
  f.tracker.current=WORLD_FRONT_CPLANE;
  f.tracker.current=WORLD_TOP_CPLANE;
  expect(f.tracker.read().epoch).not.toBe(oldEpoch);
  const t=f.arm();f.pick();
  expect(t.offerRectangleExact(f.source,()=>true).kind).toBe("blocked");
  expect(t.select(f.source)).toBe(false);
  expect(f.solve).not.toHaveBeenCalled();
  expect(f.old).not.toHaveBeenCalled();
});

it("late returned receipts cannot publish or add a blank Undo after repick, plane reset, pending replacement, or Esc",async()=>{
  for(const action of ["pick","plane","pending","escape","view"] as const){
    const pending=deferred<CanonicalReply>(), f=fixture("enrolled",pending.promise);
    const t=f.arm();let view=true;f.pick();
    const route=t.offerRectangleExact(f.source,()=>view);
    if(route.kind!=="exact")throw Error("No exact claim");
    const before=f.store.getSnapshot(), marker=f.store.marker;
    const answer=route.lease.preview(.75);
    expect(f.solve).toHaveBeenCalledOnce();
    if(action==="pick")f.pick();
    if(action==="plane"){f.tracker.current=WORLD_FRONT_CPLANE;f.tracker.current=WORLD_TOP_CPLANE;}
    if(action==="pending")await route.lease.preview(null);
    if(action==="escape")route.lease.cancel();
    if(action==="view")view=false;
    pending.resolve(native);
    expect(await answer).toBeUndefined();
    expect(f.commit).not.toHaveBeenCalled();
    expect(f.old).not.toHaveBeenCalled();
    expect(f.store.getSnapshot()).toBe(before);
    expect(f.store.marker).toBe(marker);
    expect(f.store.undo(noop,noop)).toBe(true); // the real Rectangle creation
    expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
    expect(f.store.undo(noop,noop)).toBe(false);
  }
});

it("an older signed request arriving after the newest confirmed sample cannot write twice",async()=>{
  const slow=deferred<CanonicalReply>(),f=fixture("enrolled",slow.promise);
  f.solve.mockImplementationOnce(()=>slow.promise).mockResolvedValueOnce(native);
  const t=f.arm();f.pick();
  const claim=t.offerRectangleExact(f.source,()=>true);
  if(claim.kind!=="exact")throw Error("No exact claim");
  const older=claim.lease.preview(.75);
  const newer=await claim.lease.preview(.75);
  expect(claim.lease.markRendered(newer!)).toBe(true);
  expect(await claim.lease.confirm(newer!)).toBe(true);
  slow.resolve(native);
  expect(await older).toBeUndefined();
  expect(f.commit).toHaveBeenCalledOnce();
  expect(f.store.undo(noop,noop)).toBe(true);
  expect(f.store.getSnapshot().sceneMeshes.map(m=>m.id)).toEqual([f.source.id]);
  expect(f.store.undo(noop,noop)).toBe(true);
  expect(f.store.undo(noop,noop)).toBe(false);
});


it("a new World Top rectangle beside ordinary geometry keeps ordinary P and one Undo",()=>{
  const f=fixture("enrolled",undefined,true),t=f.arm();
  expect(f.store.authoredRectangle(f.source)?.birth).toBeDefined();
  expect(f.neighbor).toBeDefined();
  const baseline=f.store.getSnapshot().sceneMeshes;
  f.pick();
  expect(t.offerRectangleExact(f.source,()=>true).kind).toBe("ordinary");
  expect(t.select(f.source)).toBe(true);
  expect(t.confirm(t.preview(.75))).toBe(true);
  expect(f.allocateShell).not.toHaveBeenCalled();
  expect(f.solve).not.toHaveBeenCalled();
  expect(f.old).toHaveBeenCalledOnce();
  const [neighbor,mesh]=f.store.getSnapshot().sceneMeshes;
  expect(neighbor).toBe(f.neighbor);
  expect(mesh?.id).toBe(f.source.id);
  expect(mesh?.positions.some(([, ,z])=>z===.75)).toBe(true);
  expect(f.store.undo(noop,noop)).toBe(true);
  expect(f.store.getSnapshot().sceneMeshes).toEqual(baseline);
});

it("an admitted exact lease cannot downgrade to ordinary when another owner arrives while Rust is pending",async()=>{
  const pending=deferred<CanonicalReply>(),f=fixture("enrolled",pending.promise),t=f.arm();
  f.pick();
  const route=t.offerRectangleExact(f.source,()=>true);
  if(route.kind!=="exact")throw Error("No exact claim");
  const answer=route.lease.preview(.75);
  let n=0;
  const neighbor=f.store.createAuthoredRectangle(corners.map(p=>({...p,x:p.x+20})),
    {...style,id:"ordinary-neighbor"},()=>("adj"+n++),noop,noop);
  expect(neighbor).toBeDefined();
  pending.resolve(native);
  expect(await answer).toBeUndefined();
  expect(route.lease.closed).toBe(true);
  expect(t.select(f.source)).toBe(false);
  expect(f.old).not.toHaveBeenCalled();
  expect(f.commit).not.toHaveBeenCalled();
  expect(f.store.getSnapshot().sceneMeshes).toEqual([f.source,neighbor]);
  expect(f.store.undo(noop,noop)).toBe(true);
  expect(f.store.getSnapshot().sceneMeshes).toEqual([f.source]);
});

it("pre-existing non-Store scene extras retain ordinary P without claiming a shell",()=>{
  const f=fixture("enrolled");
  f.placement.hasAuthoringExtras=true;
  const t=f.arm(); f.pick();
  expect(t.offerRectangleExact(f.source,()=>true).kind).toBe("ordinary");
  expect(t.select(f.source)).toBe(true);
  expect(t.confirm(t.preview(.75))).toBe(true);
  expect(f.old).toHaveBeenCalledOnce();
  expect(f.allocateShell).not.toHaveBeenCalled();
  expect(f.solve).not.toHaveBeenCalled();
  expect(f.store.undo(noop,noop)).toBe(true);
  expect(f.store.getSnapshot().sceneMeshes).toEqual([f.source]);
});

it("non-Store extras appearing after an exact claim revoke the pending receipt without routing to ordinary",async()=>{
  const pending=deferred<CanonicalReply>(),f=fixture("enrolled",pending.promise),t=f.arm();
  f.pick();
  const route=t.offerRectangleExact(f.source,()=>true);
  if(route.kind!=="exact")throw Error("No exact claim");
  const answer=route.lease.preview(.75), marker=f.store.marker;
  f.placement.hasAuthoringExtras=true;
  f.placement.forbidWrite=false;
  // The dedicated scene check revokes even when transient write gates stay open.
  expect(f.store.marker).toBe(marker);
  pending.resolve(native);
  expect(await answer).toBeUndefined();
  expect(route.lease.closed).toBe(true);
  f.placement.hasAuthoringExtras=false;
  expect(t.select(f.source)).toBe(false);
  expect(f.old).not.toHaveBeenCalled();
  expect(f.commit).not.toHaveBeenCalled();
  expect(f.store.marker).toBe(marker);
  expect(f.store.undo(noop,noop)).toBe(true);
  expect(f.store.getSnapshot().sceneMeshes).toEqual([]);
  expect(f.store.undo(noop,noop)).toBe(false);
});
