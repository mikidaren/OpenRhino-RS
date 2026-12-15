import { expect, it, vi } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import { createExactRequests, type Display, type ExactScope } from "./exactRequest";

function fixture() {
  const box = { ...makeBox(.2, 6, 3.3, {x:.1,y:0,z:1.65}), layer:"L", id:"wall" };
  const state: ExactScope = {
    session:{}, revision:1, registry:null, mode:"extend", face:null,
    meshes:[box, { ...box, id:"other", positions:box.positions.map(([x,y,z]) => [x+10,y,z]) }],
    curves:[{ id:"window", layer:"L", kind:"Polyline", closed:true,
      points:[[1,.9],[2,.9],[2,2.1],[1,2.1]].map(([y,z]) => ({x:.2,y,z})) }],
    selection:["wall"], curveSelection:["window"], layers:[{name:"L",color:[0,0,0]}], activeLayer:"L",
    hidden:[], locked:[], deleted:[], hiddenCurves:[], lockedCurves:[], busy:false, mixed:false, extras:false,
  };
  const lease = { marker:0, previewMeshes: [] as ExactScope["meshes"], protectedIds:new Set<string>() };
  const wall = { read:()=>({...state, ...lease, isStandalone:(id:string)=>!lease.protectedIds.has(id)}), busy:vi.fn(()=>false), zh:false, commit:vi.fn() };
  const host = { read:()=>state, commit:vi.fn(), log:vi.fn(), wall };
  let panel: Display = null;
  const slot = createExactRequests(d => { panel=d; });
  return { state, host, wall, slot, lease, screen:()=>panel };
}

it("previews a wall patch only, without staging a registry, replacing neighbours or consuming the curve", () => {
  const {slot, state, host, wall, screen} = fixture();
  const before = structuredClone(state);
  slot.dispatch("_MakeHole",host);
  const {ticket, candidate} = screen()!;
  expect(ticket.label).toBe("MakeHole");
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
