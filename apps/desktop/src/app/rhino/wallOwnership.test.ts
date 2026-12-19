import { describe, expect, it, vi } from "vitest";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { ExactDocumentRegistry } from "./exactDocument";
import { makeBox } from "../../core/geometry/meshBuilders";
import { addPt, rotateZPt, toPt, toVec3, type Pt } from "../../core/geometry/math";
import { hasClosedTriangleShell } from "../../core/meshVolumeGate";
import { triangleMetrics } from "../../core/geometry/triangleMetrics";
import { createWallPreviewRequests, legacyExactAuthoringNotice, previewSlot, renderWallPreviewPanel, type Display, type ExactScope } from "./useWallPreview";

/** Keep the same authored wall/opening and owner lifecycle in both
 * ordinary-neighbour and independent-layer scenarios. Each test gets a
 * fresh scope, slot, inside/preview ownership and mutable layer records. */
function fixture(options:{crossLayer?:boolean; cut?:boolean}={}){
  const {crossLayer=false,cut=false}=options;
  const layer=crossLayer?"Architecture":"L", curveLayer=crossLayer?"Default":"L";
  const box={...makeBox(.2,6,3.3,{x:.1,y:0,z:1.65}),layer,id:"wall"};
  const state:ExactScope={
    session:{},revision:1,registry:null,mode:"extend",face:null,
    meshes:crossLayer?[box]:[box,{...box,id:"other",positions:box.positions.map(([x,y,z])=>[x+10,y,z])}],
    curves:[{id:"window",layer:curveLayer,kind:"Polyline",closed:true,
      points:[[1,.9],[2,.9],[2,2.1],[1,2.1]].map(([y,z])=>({x:.2,y,z}))}],
    selection:cut?[]:["wall"],curveSelection:["window"],
    layers:(crossLayer?["Default","Architecture"]:["L"]).map(name=>({name,color:[0,0,0]})),
    activeLayer:curveLayer,hidden:[],locked:[],deleted:[],hiddenCurves:[],lockedCurves:[],
    busy:false,mixed:false,extras:false,
  };
  const lease={marker:0,previewMeshes:[] as ExactScope["meshes"],protectedIds:new Set<string>()};
  const wall={read:()=>({...state,...lease,isStandalone:(id:string)=>!lease.protectedIds.has(id)}),busy:vi.fn(()=>false),zh:false,commit:vi.fn()};
  const host={read:()=>state,commit:vi.fn(),log:vi.fn(),wall};
  let panel:Display=null;
  const slot=createWallPreviewRequests(d=>{panel=d;});
  const render=()=>renderToStaticMarkup(createElement("div",null,renderWallPreviewPanel(panel,slot,false)));
  return {state,host,wall,slot,lease,screen:()=>panel,render};
}

it("previews a wall patch only, without staging a registry, replacing neighbours or consuming the curve", () => {
  const {slot, state, host, wall, screen, render} = fixture();
  const before = structuredClone(state);
  slot.dispatch("_MakeHole",host);
  const {ticket, candidate} = screen()!;
  expect(ticket.label).toBe("MakeHole");
  expect(render()).toContain('data-exact-preview="ready"');
  const meshes = candidate!.patch.sceneMeshes;
  expect(meshes[0]).toMatchObject({id:"wall", indices:expect.any(Array)});
  expect(meshes[0].indices).toHaveLength(96);
  expect(meshes[1]).toBe(state.meshes[1]);
  slot.dispatch("SaveProject", host);
  expect(wall.commit).not.toHaveBeenCalled();
  expect(state).toEqual(before);
  slot.confirm(ticket);
  slot.confirm(ticket);
  expect(screen()).toBeNull();
  expect(render()).not.toContain("MakeHole");
  expect(wall.commit).toHaveBeenCalledTimes(1);
  expect(wall.commit.mock.calls[0][0]).toEqual({sceneMeshes:meshes,selectedMeshIds:["wall"],selectedCurveIds:[]});
  expect(wall.commit.mock.calls[0][0].sceneMeshes).toBe(meshes);
  expect(host.commit).not.toHaveBeenCalled();
});

it("rejects mixed, blocked, ambiguous or stale sources both before preview and on Confirm", () => {
  for (const change of [
    {busy:true},{mixed:true},{extras:true},{hidden:["wall"]},{locked:["wall"]},{deleted:["wall"]},
    {lockedCurves:["window"]},{hiddenCurves:["window"]},{selection:["wall","other"]},{curveSelection:[]},
    {layers:[{name:"L",layerLocked:{meshIds:[],curveIds:[]}}]}, {face:{meshId:"wall"}}, {registry:{}},
  ]) {
    const {slot, state, host, wall, screen} = fixture();
    slot.dispatch("MakeHole",host);
    const {ticket} = screen()!;
    Object.assign(state,change);
    slot.confirm(ticket);
    slot.dispatch("MakeHole",host);
    expect(screen()).toBeNull();
    expect(wall.commit).not.toHaveBeenCalled();
    expect(host.log).toHaveBeenCalledWith("error",expect.stringMatching(/MakeHole/));
  }
});

it("revokes old buttons for Esc, replacement, Delete, same-ID reopen, revisions and re-selection", () => {
  for (const revoke of ["Esc","MakeHole","Delete","session","revision","selection","tool"]) {
    const {slot, state, host, wall, screen} = fixture();
    slot.dispatch("MakeHole",host);
    const {ticket} = screen()!;
    if (revoke === "Esc") slot.cancel();
    else if (revoke === "session") state.session = {};
    else if (revoke === "revision") state.revision++;
    else if (revoke === "selection") state.selection = [...state.selection];
    else if (revoke === "tool") wall.busy.mockReturnValue(true);
    else slot.dispatch(revoke,host);
    slot.invalidate();
    slot.confirm(ticket);
    expect(wall.commit).not.toHaveBeenCalled();
  }
});

it("cancels only the dedicated preview for a keyboard delete", () => {
  const {slot,host,wall,screen} = fixture();
  slot.dispatch("MakeHole",host);
  const {ticket} = screen()!;
  expect(slot.cancel(undefined,"ExactResize")).toBe(false);
  expect(slot.cancel(undefined,"MakeHole")).toBe(true);
  expect(slot.cancel(undefined,"MakeHole")).toBe(false);
  slot.confirm(ticket);
  expect(wall.commit).not.toHaveBeenCalled();
});

it("never turns a radius, depth, or macro into a through cut", () => {
  const {slot,host,screen} = fixture();
  for (const cmd of ["MakeHole Radius=3","MakeHole 1","MakeHole Depth=1"]) {
    expect(slot.dispatch(cmd,host)).toBeUndefined();
  }
  expect(slot.dispatch("MakeHole",{...host, wall:undefined})).toBeUndefined();
  expect(screen()).toBeNull();
});

function cutFixture() {
  const f=fixture();
  f.state.selection=[];
  const arm=()=>f.slot.wallCut(f.wall,f.host.log);
  return {...f,arm};
}

it("Cut uses a separate drag, preserves selection and waits for one shared Confirm",()=>{
  const {arm,slot,state,wall,screen}=cutFixture();
  const start=structuredClone(state);
  const cut=arm()!;
  expect(cut.axis).toBe(0);
  const drag=cut.begin()!;
  expect(drag.sample(-.21)).toBe(true);
  expect(screen()?.dragMeshes?.[0].indices).toHaveLength(96);
  expect(drag.sample(-.19)).toBe(false);
  expect(screen()).toBeNull();
  drag.release(-.2);
  const {ticket,candidate}=screen()!;
  expect(ticket.label).toBe("MakeHole");
  expect(candidate!.patch.sceneMeshes[1]).toBe(state.meshes[1]);
  expect(state).toEqual(start);
  expect(wall.commit).not.toHaveBeenCalled();
  slot.confirm(ticket); slot.confirm(ticket);
  expect(wall.commit).toHaveBeenCalledTimes(1);
  expect(wall.commit.mock.calls[0][0]).toMatchObject({selectedMeshIds:[],selectedCurveIds:["window"]});
});

it("Cut never cuts through a second touched, hidden, locked or unsupported envelope",()=>{
  for (const mask of ["locked","hidden","deleted"] as const) {
    const {arm,state,wall,screen}=cutFixture();
    const [box,other]=state.meshes;
    state[mask]=["other"];
    other.positions=box.positions.map(([x,y,z])=>[x-.5,y,z]);
    other.indices=[];
    const drag=arm()!.begin()!;
    expect(drag.sample(-.4)).toBe(true);
    expect(drag.sample(-.5)).toBe(false);
    drag.release(-.75);
    expect(screen()).toBeNull();
    expect(wall.commit).not.toHaveBeenCalled();
    other.positions=box.positions;
    expect(arm()).toBeUndefined();
  }
});

it("Cut refuses off-face profiles, mixed authority, competing gestures and partial sweeps",()=>{
  for(const patch of [{selection:["wall"]},{curveSelection:["window","other"]},{busy:true},{extras:true},
      {locked:["wall"]},{hiddenCurves:["window"]},{mixed:true}]) {
    const {arm,state}=cutFixture();
    Object.assign(state,patch);
    expect(arm()).toBeUndefined();
  }
  const f=cutFixture();
  f.state.curves[0].points[0].x-=1e-12;
  expect(f.arm()).toBeUndefined();
  for (const d of [-.19999999999999998,0,.21,NaN,Infinity]) {
    const {arm,wall,screen}=cutFixture();
    const drag=arm()!.begin()!;
    expect(drag.sample(-.21)).toBe(true);
    drag.release(d);
    expect(screen()).toBeNull();
    expect(wall.commit).not.toHaveBeenCalled();
  }
});

it("Cut never publishes a previous drag after cancellation, selection change or document switch",()=>{
  for (const patch of [{revision:2},{session:{}},{curveSelection:["window"]},{selection:["wall"]},
    {hidden:["wall"]},{lockedCurves:["window"]},{busy:true},null]) {
    const {arm,state,wall,screen,slot}=cutFixture();
    const drag=arm()!.begin()!;
    drag.sample(-.3);
    if (patch) Object.assign(state,patch);
    else drag.cancel();
    drag.release(-.3);
    expect(screen()).toBeNull();
    expect(wall.commit).not.toHaveBeenCalled();
  }
  const {arm,state,wall,screen,slot}=cutFixture();
  arm()!.begin()!.release(-.2);
  const {ticket}=screen()!;
  state.curveSelection=[];
  slot.confirm(ticket);
  expect(wall.commit).not.toHaveBeenCalled();
});

it.each([0,.2])("Cut reuses only the ghost for side %s; release independently rebuilds the confirmed wall",side=>{
  const {arm,slot,wall,screen,state}=cutFixture();
  for (const p of state.curves[0].points) p.x=side;
  const sign=side===0 ? 1 : -1;
  const drag=arm()!.begin()!;
  expect(drag.sample(.2*sign)).toBe(true);
  const ghost=screen()!.dragMeshes![0];
  expect(drag.sample(.3*sign)).toBe(true);
  for (const d of [0,.19999999999999998,-.2,Infinity,NaN]) {
    expect(drag.sample(d*sign)).toBe(false);
    expect(screen()).toBeNull();
    expect(drag.sample(.2*sign)).toBe(true);
    expect(screen()!.dragMeshes![0]).toBe(ghost);
  }
  drag.release(.25*sign);
  const {ticket,candidate}=screen()!;
  const replacement=candidate!.patch.sceneMeshes[0];
  expect(replacement).not.toBe(ghost);
  expect(replacement).toEqual(ghost);
  slot.confirm(ticket);
  expect(wall.commit.mock.calls[0][0].sceneMeshes[0]).toBe(replacement);
});

it("permits distant owned furniture without leasing the exact-document scope", () => {
  const {state,wall,host,slot,screen,lease} = fixture();
  lease.protectedIds.add("other");
  const exactOnly = {...host,read:()=>({...state,busy:true})};
  slot.dispatch("MakeHole",exactOnly);
  const candidate = screen()!;
  expect(wall.commit).not.toHaveBeenCalled();
  expect(candidate.candidate?.patch.sceneMeshes[1]).toBe(state.meshes[1]);
  slot.confirm(candidate.ticket);
  expect(wall.commit).toHaveBeenCalledTimes(1);
});

it.each(["wall","window"])("refuses a protected %s or a lease invalidated during review", id => {
  const f=fixture();
  f.slot.dispatch("MakeHole",f.host);
  const ticket=f.screen()!.ticket;
  f.lease.protectedIds.add(id);
  f.slot.confirm(ticket);
  expect(f.wall.commit).not.toHaveBeenCalled();
  f.slot.dispatch("MakeHole",f.host);
  expect(f.screen()).toBeNull();
  f.lease.protectedIds.clear();
  f.slot.dispatch("MakeHole",f.host);
  const valid=f.screen()!.ticket;
  f.lease.marker++;
  f.slot.confirm(valid);
  expect(f.wall.commit).not.toHaveBeenCalled();
});

it("Cut ignores distant ownership but keeps generated geometry in the sweep", () => {
  const {arm,state,wall,screen,slot,lease} = cutFixture();
  lease.protectedIds.add("other");
  const distant = arm()!.begin()!;
  distant.release(-.21);
  const ticket = screen()!.ticket;
  const mesh = {...state.meshes[0],id:"evaluated",positions:state.meshes[0].positions.map(
    ([x,y,z]): [number,number,number] => [x-.5,y,z])};
  lease.previewMeshes = [mesh];
  slot.confirm(ticket);
  expect(wall.commit).not.toHaveBeenCalled();

  const fresh = arm()!.begin()!;
  expect(fresh.sample(-.21)).toBe(true);
  expect(fresh.sample(-.6)).toBe(false);
  fresh.release(-.6);
  expect(screen()).toBeNull();
  expect(wall.commit).not.toHaveBeenCalled();
  const shortOfBlocker=arm()!.begin()!;
  shortOfBlocker.release(-.21);
  slot.confirm(screen()!.ticket);
  const patch = wall.commit.mock.calls[0][0];
  expect(patch.sceneMeshes).toHaveLength(state.meshes.length);
  expect(patch.sceneMeshes[1]).toBe(state.meshes[1]);
  expect(patch.sceneMeshes.some((m:{id:string})=>m.id===mesh.id)).toBe(false);
});
it.each([0,.2])("gives inward progress instead of raw signed world travel (face %s)", side => {
  const {state,arm} = cutFixture();
  for (const p of state.curves[0].points) p.x=side;
  const cut = arm()!;
  const sign = side === 0 ? 1 : -1;
  expect(cut.thickness).toBe(.2);
  expect(cut.inwardDistance(.1*sign)).toBe(.1);
  expect(cut.inwardDistance(-.1*sign)).toBe(-.1);
});

function turnedWall(degrees: number, offset: Pt = [0,0,0]) {
  const f=fixture(), radians=degrees*Math.PI/180;
  const turn = (p: Pt) => addPt(rotateZPt(p,[0,0,0],radians),offset);
  f.state.meshes[0]={...f.state.meshes[0],positions:f.state.meshes[0].positions.map(turn)};
  f.state.curves[0]={...f.state.curves[0],points:f.state.curves[0].points.map(p=>toVec3(turn(toPt(p))))};
  return f;
}

it.each([[30,[0,0,0]],[-45,[33,-78,4]]] as const)(
  "previews a through-opening in a straight vertical box rotated %d degrees in plan",
  (angle, offset) => {
    const {state,slot,host,wall,screen}=turnedWall(angle,[...offset]);
    const original=structuredClone(state);
    const source=state.meshes[0];
    slot.dispatch("MakeHole",host);
    const display=screen();
    expect(display?.ticket.label).toBe("MakeHole");
    const cut=display!.candidate!.patch.sceneMeshes[0];
    expect(display!.candidate!.patch.sceneMeshes[1]).toBe(state.meshes[1]);
    expect(cut.id).toBe(source.id);
    expect(hasClosedTriangleShell(cut)).toBe(true);
    const {signedVolume,surfaceArea}=triangleMetrics(cut.positions,cut.indices);
    expect(signedVolume).toBeCloseTo(3.72,10);
    expect(surfaceArea).toBeCloseTo(41.8,10);
    const corners=new Set(cut.positions.map(p=>p.join(",")));
    expect(source.positions.every(p=>corners.has(p.join(",")))).toBe(true);
    expect(cut.positions.some(p=>source.positions.includes(p))).toBe(false);
    expect(state).toEqual(original);
    expect(wall.commit).not.toHaveBeenCalled();
    slot.confirm(display!.ticket);
    slot.confirm(display!.ticket);
    expect(wall.commit).toHaveBeenCalledOnce();
    expect(wall.commit.mock.calls[0][0].sceneMeshes[0]).toBe(cut);
  },
);

it.each(["off-face","skewed-loop","bow-tie","touches-perimeter","sheared-box","tilted-box","inverted-box"] as const)(
  "refuses a %s in the rotated wall path without publishing a preview", variant => {
    const {state,slot,host,wall,screen}=turnedWall(30), mesh=state.meshes[0], outline=state.curves[0];
    const angular=Math.PI/6;
    if(variant==="off-face") outline.points=outline.points.map(p=>({...p,x:p.x+.001*Math.cos(angular),y:p.y+.001*Math.sin(angular)}));
    if(variant==="skewed-loop") outline.points[0].z+=.001;
    if(variant==="bow-tie") [outline.points[1],outline.points[2]]=[outline.points[2],outline.points[1]];
    if(variant==="touches-perimeter") outline.points[0].z=outline.points[1].z=0;
    if(variant==="sheared-box") mesh.positions=mesh.positions.map(([x,y,z])=>[x+z*.01,y,z]);
    if(variant==="tilted-box") {
      const roll=.1;
      mesh.positions=mesh.positions.map(([x,y,z])=>[x,y*Math.cos(roll)-z*Math.sin(roll),y*Math.sin(roll)+z*Math.cos(roll)]);
    }
    if(variant==="inverted-box") mesh.indices=mesh.indices.map((v,i,a)=>i%3===1?a[i+1]:i%3===2?a[i-1]:v);
    slot.dispatch("MakeHole",host);
    expect(screen()).toBeNull();
    expect(wall.commit).not.toHaveBeenCalled();
  },
);

describe('ordinary wall and profile layer ownership',()=>{
  function layerFixture(cut:boolean){
    const f=fixture({crossLayer:true,cut});
    const preview=()=>{
      if(cut)f.slot.wallCut(f.wall,f.host.log)?.begin()?.release(-.21);
      else f.slot.dispatch("MakeHole",f.host);
      return f.screen();
    };
    return {...f,preview};
  }

  for (const cut of [false,true]) {
    const tool = cut ? "Cut" : "MakeHole";
    it(tool+" preserves both original layers and IDs", () => {
      const {state,wall,slot,preview} = layerFixture(cut);
      const before = structuredClone(state);
      const ready = preview()!;
      expect(wall.commit).not.toHaveBeenCalled();
      slot.confirm(ready.ticket);
      expect(wall.commit).toHaveBeenCalledTimes(1);
      const patch = wall.commit.mock.calls[0][0];
      expect(patch.sceneMeshes[0]).toMatchObject({id:"wall",layer:"Architecture"});
      expect(patch.sceneMeshes[0].indices).toHaveLength(96);
      expect(patch).not.toHaveProperty("sceneCurves");
      expect(patch).not.toHaveProperty("layers");
      expect(state).toEqual(before);
    });

    it(tool+" rechecks either layer on Confirm even if the mask changes in place", () => {
      for (const k of [0,1]) for (const reason of ["missing","duplicate","layerLocked","layerHidden"] as const) {
        const {state,wall,slot,preview} = layerFixture(cut);
        const ready = preview()!;
        if (reason === "missing") state.layers.splice(k,1);
        else if (reason === "duplicate") state.layers.push({...state.layers[k]});
        else state.layers[k][reason] = {meshIds:[],curveIds:[]};
        slot.confirm(ready.ticket);
        expect(preview()).toBeNull();
        expect(wall.commit).not.toHaveBeenCalled();
      }
    });
  }
});


describe("retired aliases against an archived exact owner",()=>{
  function legacyArchiveFixture() {
    const mesh = {...makeBox(1,2,3,{x:0,y:0,z:0}),id:"b",layer:"L"};
    const registry = ExactDocumentRegistry.from([{
      shellId:"b",volume:6,triangleFaceIds:Array(12).fill("b/face/z+"),
      archive:{version:2,unit:"m",body:{local:{shellId:"b",solid:{}},
        placement:{origin:[0,0,0],xAxis:[1,0,0],yAxis:[0,1,0],zAxis:[0,0,1]}}},
    }]);
    const state:ExactScope={session:{},revision:0,mode:"extend",registry,meshes:[mesh],curves:[],
      selection:["b"],curveSelection:[],face:null,layers:[{name:"L",color:[0,0,0]}],activeLayer:"L",
      hidden:[],locked:[],deleted:[],hiddenCurves:[],lockedCurves:[],busy:false,mixed:false,extras:false};
    const host={read:vi.fn(()=>state),commit:vi.fn(),log:vi.fn()};
    const show=vi.fn<(d:Display)=>void>();
    return {host,show,request:createWallPreviewRequests(show),state,mesh,registry};
  }

  it.each([
    ["ExactBox 4 3 2 Origin=15,0,0 Yaw=90","Use Box"],
    ["_ExactMove 1 2 3 Preview","Use Move"],
    ["-ExactExtrude 0.2 Front Hole","ExtrudeContour"],
    ["ExactExtrude 0.2 CPlane","ExtrudeContour"],
    ["ExactExtrude 0.2 Pair","ExtrudeContour"],
    ["!ExactResize 1 Preview","OffsetFace"],
    ["_ExactOpenRect","CutOpening"],
    ["ExactSplitThickness","use Split"],
  ])("refuses retired %s without consulting or mutating a loaded legacy owner",async(command,hint)=>{
    const {host,show,request,state,mesh,registry}=legacyArchiveFixture();
    await request.dispatch(command,host);
    expect(host.log).toHaveBeenCalledTimes(1);
    expect(host.log).toHaveBeenCalledWith("error",expect.stringContaining(hint));
    expect(host.read).not.toHaveBeenCalled();
    expect(host.commit).not.toHaveBeenCalled();
    expect(show).not.toHaveBeenCalled();
    expect(state.registry).toBe(registry);
    expect(state.meshes[0]).toBe(mesh);
  });

  it.each(["Box","Move","ExtrudeContour","PushPull","Cap","MakeHole","Undo","Save"])(
    "does not intercept supported tool %s as a retired alias",command=>{
      expect(legacyExactAuthoringNotice(command)).toBeUndefined();
    },
  );
});

describe("wall preview lease and React projection",()=>{
  it("consumes the same opaque result exactly once; revoked buttons cannot commit newer work",()=>{
    const publish=vi.fn(), show=vi.fn();
    const slot=previewSlot(show);
    const result={} as Parameters<ReturnType<typeof slot.start>["ready"]>[0];
    const old=slot.start(()=>true,publish), oldTicket=show.mock.calls[0]![0].ticket;
    const replacement=slot.start(()=>true,publish), ticket=show.mock.calls[1]![0].ticket;
    old.ready(result);
    expect(old.dismiss()).toBe(false);
    replacement.ready(result);
    slot.confirm(oldTicket);
    expect(publish).not.toHaveBeenCalled();
    slot.confirm(ticket);
    slot.confirm(ticket);
    expect(publish).toHaveBeenCalledTimes(1);
    expect(publish.mock.calls[0]![0]).toBe(result);
  });

  it("rejects late work, invalidated preview and changed owner at confirmation",()=>{
    const publish=vi.fn(),show=vi.fn(),slot=previewSlot(show);
    const result={} as Parameters<ReturnType<typeof slot.start>["ready"]>[0];
    let current=true;
    const pending=slot.start(()=>current,publish);
    slot.cancel();
    pending.ready(result);
    expect(show).toHaveBeenLastCalledWith(null);
    for(const invalidate of [true,false]){
      current=true;
      slot.start(()=>current,publish).ready(result);
      const ticket=show.mock.calls[show.mock.calls.length-1]![0].ticket;
      current=false;
      if(invalidate)slot.invalidate();
      slot.confirm(ticket);
      expect(show).toHaveBeenLastCalledWith(null);
      expect(publish).not.toHaveBeenCalled();
    }
  });

  it("grants only the newest direct request one publication, in either response order",()=>{
    for(const newerFirst of [false,true]){
      const publish=vi.fn(),show=vi.fn(),slot=previewSlot(show);
      const a=slot.start(()=>true,publish,"direct"), b=slot.start(()=>true,publish,"direct");
      const old={} as Parameters<typeof a.ready>[0], next={} as typeof old;
      if(newerFirst) b.ready(next);
      a.ready(old);
      expect(a.dismiss()).toBe(false);
      b.ready(next);
      b.ready(next);
      expect(publish).toHaveBeenCalledTimes(1);
      expect(publish.mock.calls[0]![0]).toBe(next);
      expect(show.mock.calls.every(([value])=>value===null)).toBe(true);
      expect(slot.cancel()).toBe(false);
    }
  });

  it("revokes direct work on Esc, stale selection, or a newer preview and vice versa",()=>{
    const publish=vi.fn(),show=vi.fn(),slot=previewSlot(show);
    const result={} as Parameters<ReturnType<typeof slot.start>["ready"]>[0];
    const cancelled=slot.start(()=>true,publish,"direct");
    slot.cancel(); cancelled.ready(result);
    let valid=true;
    const stale=slot.start(()=>valid,publish,"direct");
    valid=false; stale.ready(result);
    const direct=slot.start(()=>true,publish,"direct");
    const preview=slot.start(()=>true,publish,"preview");
    direct.ready(result); preview.ready(result);
    const ticket=show.mock.calls[show.mock.calls.length-1]![0].ticket;
    const replacement=slot.start(()=>true,publish,"direct");
    slot.confirm(ticket);
    expect(publish).not.toHaveBeenCalled();
    replacement.ready(result);
    expect(publish).toHaveBeenCalledTimes(1);
  });

  it("keeps a throwing direct publication distinguishable from a superseded reply",()=>{
    const slot=previewSlot(vi.fn());
    const publish=vi.fn(()=>{throw Error("commit failed");});
    const request=slot.start(()=>true,publish,"direct");
    const result={} as Parameters<typeof request.ready>[0];
    expect(()=>request.ready(result)).toThrow("commit failed");
    expect(request.dismiss()).toBe(true);
    request.ready(result);
    expect(publish).toHaveBeenCalledTimes(1);
  });

  it("holds the save guard through worker confirmation, even when the panel is invalidated", async()=>{
    const show=vi.fn(), slot=previewSlot(show);
    let valid=true, finish!:()=>void;
    const worker=new Promise<void>(resolve=>{finish=resolve;});
    const preview=slot.start(()=>valid,vi.fn());
    const ticket=show.mock.calls[0]![0].ticket;
    preview.ready({message:"ready",patch:{sceneMeshes:[]},confirm:()=>worker});
    expect(slot.isSubmitting()).toBe(false);
    slot.confirm(ticket);
    expect(slot.isSubmitting()).toBe(true);
    valid=false;slot.invalidate();
    expect(show).toHaveBeenLastCalledWith(expect.objectContaining({confirming:true}));
    slot.cancel(ticket);
    expect(slot.isSubmitting()).toBe(true);
    finish();await worker;
    expect(slot.isSubmitting()).toBe(false);
  });

  it("releases the save guard when the asynchronous confirmation rejects",async()=>{
    const show=vi.fn(), slot=previewSlot(show);
    let reject!:(e:Error)=>void;
    const worker=new Promise<void>((_,r)=>{reject=r;});
    const preview=slot.start(()=>true,vi.fn());
    preview.ready({message:"ready",patch:{sceneMeshes:[]},confirm:()=>worker});
    slot.confirm(show.mock.calls[0]![0].ticket);
    expect(slot.isSubmitting()).toBe(true);
    reject(Error("cancelled"));await worker.catch(()=>{});
    expect(slot.isSubmitting()).toBe(false);
  });


  it("projects lease pending, readiness and drag/cancel state to the React panel",()=>{
    let visible:Display=null;
    const slot=previewSlot(d=>{visible=d;});
    const render=()=>renderToStaticMarkup(createElement("div",null,renderWallPreviewPanel(visible,slot,false)));
    const request=slot.start(()=>true,vi.fn(),"preview","MakeHole");
    expect(render()).toContain('data-exact-preview="pending"');
    expect(render()).toContain('disabled=""');
    request.ready({message:"Opening preview",patch:{sceneMeshes:[]}});
    expect(render()).toContain('data-exact-preview="ready"');
    expect(render()).toContain('Opening preview');
    expect(slot.cancel(undefined,"MakeHole")).toBe(true);
    expect(render()).not.toContain('MakeHole');
    const drag=slot.start(()=>true,vi.fn(),"drag","MakeHole");
    drag.drag([]);
    expect(render()).not.toContain('MakeHole');
  });
});
