import * as THREE from "three";
import { afterEach, expect, it, vi } from "vitest";
import { DEFAULT_RHINO_OPTIONS, extractCoplanarFaceRegion } from "../rhino/arch";
import { makeBox } from "../core/geometry/meshBuilders";
import { beginPushPull } from "../app/rhino/pushPullEdit";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { GumballGestureHost } from "./gumballGesturePorts";
import { createGumballGestureSession } from "./gumballGestureSession";
import { KernelReadDisplay } from "./kernelReadDisplay";
import {mountExactGripPreview} from "./exactGripPreviewSceneV2";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {bindExactSubobjectEditV2} from "../app/exactSubobjectEditV2";
import { PointerOwner } from "./pointerOwner";
import { mountViewportGumball } from "./viewportGumballController";
import { bindGumballPreviewFrames } from "./gumballCopyPreview";
import { createQuadFrameGate } from "./quadFrameGate";
import { bindViewportPointerFlow } from "./useViewportPointerFlow";
import type { PointerFlowHost } from "./viewportPointerPorts";

const live = <T>(current: T) => ({ current });
const axis = new THREE.Vector3(1, 0, 0);
const move = { kind: "move" as const, axisIndex: 0, axisLocal: axis };
const release = { handle: move, axisWorld: axis, distance: 0, copy: false };

function scene() {
  const obj = new THREE.Object3D();
  obj.position.set(3, -1, 2);
  const mesh = {...makeBox(6, 4, 3, {x: 0, y: 0, z: 1.5}), id: "box"};
  const commit = vi.fn();
  const pivot = new THREE.Object3D();
  const overlay = new THREE.Group(), feedback = vi.fn();
  const host: GumballGestureHost = {
    pivotRef: live(pivot), gumballRef: live(null), subObjectRef: live(null),
    subObjectDragRef: live({active: false, startCentroid: new THREE.Vector3(), distance: 0}),
    meshesDataRef: live(new Map([[mesh.id, mesh]])), curvesDataRef: live([]),
    recordsRef: live([{id: mesh.id, object: obj}]), curveRecordsRef: live([]),
    selectedRef: live([mesh.id]), lockedRef: live([]), selectedCurveRef: live([]), lockedCurveRef: live([]),
    selectedLightIdRef: live(null), selectedAnnotationIdRef: live(null),
    optionsRef: live(DEFAULT_RHINO_OPTIONS), aidsRef: live({gumball: true}),
    interactionProfileRef: live("rhino"), sessionRef: live(null),
    callbacksRef: live({onGumballTransform: commit}), gumballSnapshotRef: live(null),
    blockDrags: live(new WeakMap()), exactGumballSnapshots: live(new WeakSet()), exactUi: live({hiddenMeshIds: [],hiddenCurveIds:[]}),
    exactBinding: live(undefined), kernelDisplayRef: live(null), auxDragRef: live(null),
    gumballCenterDragRef: live(null), customGumballPivotRef: live(null), gumballCopyRef: live(false),
    gumballDraggingRef: live(false), altKeyHeldRef: live(false), ctrlKeyHeldRef: live(false),
    staticOrbitKey: live({}), surfaceExtrudeLease: live(null), gumballNumericRef: live(null),
    gumballNumericInputRef: live(null), mountRef: live(null), canvasWrapRef: live(null),
    panesRef: live(new Map()), activePaneRef: live("top"), paneRectForPreset: (_, w, h) => ({left:0, top:0, width:w, height:h}),
    previewGroupRef: live(new THREE.Group()), pushPullPreviewRef: live(overlay),
    subObjectGroupRef: live(new THREE.Group()), faceMask: live(null), previewFrame: live(null),
    setPushPullUi: feedback, setGumballCopy: value => { host.gumballCopyRef.current = value; },
    setGumballDraggingUi: vi.fn(), setExactScaleFeedback: vi.fn(), setGumballNumeric: vi.fn(),
    setGumballNumericText: vi.fn(), revokeCurvePilot: vi.fn(), updateControlsEnabled: vi.fn(),
  };
  const session = createGumballGestureSession(host);
  return { host, session, obj, mesh, pivot, overlay, commit, feedback };
}

afterEach(() => vi.unstubAllGlobals());

// Use the actual ortho ray, physical move-arrow hit proxy, and native event subscriptions.
function mountHandle(t: ReturnType<typeof scene>) {
  const win = Object.assign(new EventTarget(), {navigator: {platform: "Win32"}, clearTimeout});
  const canvas = Object.assign(new EventTarget(), {style: {}});
  vi.stubGlobal("window", win);
  const camera = new THREE.OrthographicCamera(-10, 10, 10, -10, .1, 100);
  camera.position.z = 10;
  camera.updateMatrixWorld(true);
  const owner = new PointerOwner(), sceneRoot = new THREE.Scene(), s = t.session;
  const {gumball, pivot} = mountViewportGumball({
    scene: sceneRoot, owner, domElement: canvas as unknown as HTMLElement,
    toNdc: (x, y) => new THREE.Vector2(x/400, -y/300),
    getCamera: () => camera, exactSubGripActive:()=>!!t.host.exactUi.current.exactSubPickV2, isCopy: () => t.host.gumballCopyRef.current,
    centerDragging: () => !!t.host.gumballCenterDragRef.current, resetCenter: s.resetCustomGumballPivot,
    onDragStart: s.startGumballDrag, onPreview: s.applyGumballPreview,onExtrudePreview:s.previewGumballExtrude,
    onCommit: s.commitRhinoGumballDrag, onCancel: s.cancelHandleDrag, onClick: s.openGumballNumericInput,
  });
  t.host.pivotRef.current = pivot;
  t.host.gumballRef.current = gumball;
  gumball.setEnabled(true);
  gumball.update(camera);
  // 60 CSS px corresponds to world X = 1.5, inside the visible red shaft.
  const pointer = (event: string, x: number, mods?: { altKey?: boolean; ctrlKey?: boolean }) => {
    const target = event === "pointerdown" ? canvas : win;
    target.dispatchEvent(Object.assign(new Event(event, {cancelable:true}),
      {pointerId: 1, pointerType: "mouse", button: 0, clientX: x, clientY: 0, ctrlKey: mods?.ctrlKey ?? false, altKey: mods?.altKey ?? false}));
  };
  return { gumball, owner, pointer, pivot, camera, win };
}

it("clicks the X arrow, keeps invalid input open, then commits only the new value once before blur", () => {
  const t = scene(), {gumball, owner, pointer} = mountHandle(t);
  try {
    expect(gumball.pick(60, 0)).toMatchObject({kind: "move", axisIndex: 0});
    pointer("pointerdown", 60);
    expect(owner.owns("gumball", 1)).toBe(true);
    pointer("pointerup", 60);
    expect(t.host.gumballNumericRef.current?.handle.kind).toBe("move");
    expect(t.commit).not.toHaveBeenCalled();
    const select = vi.fn();
    t.host.gumballNumericInputRef.current = {select};
    t.session.applyGumballNumericInput("not a distance");
    expect(select).toHaveBeenCalledOnce();
    expect(t.host.gumballNumericRef.current).not.toBeNull();
    const currentWrite = vi.fn();
    t.host.callbacksRef.current = {onGumballTransform: currentWrite};
    t.session.applyGumballNumericInput("2+3");
    t.session.cancelGumballNumericInput();
    t.session.applyGumballNumericInput("9");
    expect(currentWrite).toHaveBeenCalledOnce();
    expect(currentWrite).toHaveBeenCalledWith(["box"], expect.objectContaining({translate:[5,0,0], copy:false}));
    expect(t.obj.position.toArray()).toEqual([8,-1,2]);
    expect(t.commit).not.toHaveBeenCalled();
    expect(owner.mode).toBe("idle");
  } finally { gumball.dispose(); }
});

it("rolls a physical drag back on Escape, ignores delayed pointerup and allows the next drag", () => {
  const t = scene(), {gumball, owner, pointer, pivot} = mountHandle(t);
  try {
    pointer("pointerdown", 60); pointer("pointermove", 100);
    expect(t.obj.position.x).toBeCloseTo(4);
    t.session.cancelHandleDrag();
    pointer("pointerup", 100);
    expect(t.obj.position.toArray()).toEqual([3,-1,2]);
    expect(pivot.position.toArray()).toEqual([0,0,0]);
    expect(owner.mode).toBe("idle");
    expect(t.commit).not.toHaveBeenCalled();
    pointer("pointerdown", 60); pointer("pointermove", 140); pointer("pointerup", 140);
    expect(t.commit).toHaveBeenCalledOnce();
    expect(t.obj.position.x).toBeCloseTo(5);
  } finally { gumball.dispose(); }
});

it.each([
  ["rhino", "blur"],
  ["rhino", "visibilitychange"],
  ["sketchup", "blur"],
  ["sketchup", "visibilitychange"],
] as const)("does not copy a %s move after %s loses the Control key-up", (profile, loss) => {
  const t = scene(), {gumball, owner, pointer, pivot, win, camera} = mountHandle(t);
  const noop = () => {};
  const ownerDocument = Object.assign(new EventTarget(), {visibilityState: "visible"});
  const wrap = Object.assign(new EventTarget(), {ownerDocument}) as unknown as HTMLDivElement;
  t.host.interactionProfileRef.current = profile;
  const unbind = bindViewportPointerFlow({
    ...t.host, pointerOwner: owner, downInfoRef: live(null), ctrlDollyRef: live(null),
    axisLock: live(null), hoverGripMeshRef: live(null), lastHoverPickRef: live(null),
    setMarquee: noop, finishGripDrag: noop, cancelHandleDrag: t.session.cancelHandleDrag,
    smartTrack: {registerHovered: () => null, clearTracking: noop},
    setRhinoAlt: () => false, clearRhinoDirection: noop, setReferenceCue: noop,
    setInferredAxis: noop, setHoverSnap: noop, setHoverScreen: noop, clearPickMarker: noop,
  } as unknown as PointerFlowHost, wrap);
  const drag = (ctrlKey = false) => {
    pointer("pointerdown", 60, {ctrlKey});
    pointer("pointermove", 140, {ctrlKey});
    pointer("pointerup", 140, {ctrlKey});
  };
  try {
    win.dispatchEvent(Object.assign(new Event("keydown"), {key: "Control", ctrlKey: true}));
    if (loss === "blur") win.dispatchEvent(new Event("blur"));
    else {
      ownerDocument.visibilityState = "hidden";
      ownerDocument.dispatchEvent(new Event("visibilitychange"));
      ownerDocument.visibilityState = "visible";
      ownerDocument.dispatchEvent(new Event("visibilitychange"));
    }
    // Focus returned without keyup: pointer events carry no modifiers.
    drag();
    expect(t.commit).toHaveBeenCalledOnce();
    expect(t.commit).toHaveBeenCalledWith(["box"], expect.objectContaining({copy: false}));
    expect(t.obj.position.x).toBeCloseTo(5);
    // A genuinely held modifier at the next press still requests Copy.
    pivot.position.set(0, 0, 0);
    pivot.updateMatrixWorld(true);
    gumball.update(camera);
    drag(true);
    expect(t.commit).toHaveBeenCalledTimes(2);
    expect(t.commit).toHaveBeenLastCalledWith(["box"], expect.objectContaining({copy: true}));
    expect(t.obj.position.x).toBeCloseTo(5);
  } finally { unbind(); gumball.dispose(); }
});

it("rejects a replaced exact read without dispatching a legacy transform; a fresh lease applies once", () => {
  const t = scene(), display = new KernelReadDisplay(), write = vi.fn(() => true);
  const view: KernelReadProjectionV2 = {documentId:"doc", revision:2, undoDepth:0, redoDepth:0, unavailable:[], caches:[{
    bodyId:"exact", placement:{origin:{x:0,y:0,z:0}, x_axis:{x:1,y:0,z:0}, y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[[0,0,0],[1,0,0],[0,1,0]], normals:[[0,0,1],[0,0,1],[0,0,1]], indices:[0,1,2],
    edges:[[0,0,0],[1,0,0]], triangleFaceIds:["f"], edgeSegmentIds:["e"],
  }],curveCaches:[{entityId:"exact-curve",representation:"line",placement:{origin:{x:3,y:0,z:0},
    x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},positions:[[0,0,0],[1,0,0]]}]};
  const selection={bodies:view.caches,curves:view.curveCaches!,targets:[{kind:"entity" as const,id:"exact"},{kind:"entity" as const,id:"exact-curve"}]};
  try {
    t.host.kernelDisplayRef.current = display;
    const snap={snapshot:{view},selection};
    t.host.exactUi.current = {exactGumballSelectionV2:snap,onBeginExactGumballV2:() => write,hiddenMeshIds:[],hiddenCurveIds:[]};
    t.host.exactBinding.current = {view};
    display.sync(undefined, view);
    const box=display.exactGumballTargetsV2(view,selection)?.box;
    expect(box?.getCenter(new THREE.Vector3()).toArray()).toEqual([2,.5,0]);
    const children=[...display.group.children];
    t.session.startGumballDrag(move, false, false);
    expect(t.host.gumballSnapshotRef.current).not.toBeNull();
    t.pivot.position.x = 4;
    t.session.applyGumballPreview();
    expect(display.group.children).toHaveLength(4);
    expect(display.group.children[3].matrix.elements[12]).toBe(7);
    expect(children[1].position.x).toBe(3);
    const next = {...view, revision:3};
    t.host.exactBinding.current = {view:next};
    display.sync(undefined, next);
    t.session.commitRhinoGumballDrag(release);
    expect(write).not.toHaveBeenCalled();
    expect(t.pivot.position.x).toBe(0);
    expect(display.group.children).toHaveLength(2);
    t.host.exactUi.current.exactGumballSelectionV2={snapshot:{view:next},selection};
    t.session.startGumballDrag(move, true, true);
    t.pivot.position.y = 2;
    t.session.commitRhinoGumballDrag(release);
    t.session.commitRhinoGumballDrag(release);
    expect(write).toHaveBeenCalledOnce();
    expect(write).toHaveBeenCalledWith(expect.objectContaining({translate:[0,2,0],copy:true}));
    expect(t.commit).not.toHaveBeenCalled();
  } finally { display.dispose(); }
});

it("coalesces a real face shell, disposes it and restores the original visibility on cancellation", () => {
  const t = scene(), frames = new Map<number, FrameRequestCallback>();
  let next = 0;
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {frames.set(++next,cb); return next;});
  vi.stubGlobal("cancelAnimationFrame", (id: number) => {frames.delete(id);});
  const face = Array.from({length: 12}, (_, i) => extractCoplanarFaceRegion(t.mesh, i)!).find(f => f.normal[2] === 1)!;
  t.host.subObjectRef.current = face;
  t.pivot.position.fromArray(face.centroid);
  const write = vi.fn();
  t.host.callbacksRef.current = {onBeginPushPull:(f,extrude,m) => beginPushPull(m,f,extrude), onSubObjectPushPullDrag:write};
  t.host.subObjectGroupRef.current!.visible = false;
  const z = {kind:"move" as const, axisIndex:2, axisLocal:new THREE.Vector3(0,0,1)};
  t.session.startGumballDrag(z, false, false);
  t.pivot.position.z += 2;
  t.session.applyGumballPreview();
  expect(frames.size).toBe(1);
  const [id, cb] = [...frames][0]!;
  frames.delete(id); cb(12);
  const shell = t.overlay.getObjectByName("PushPullCandidate") as THREE.Mesh;
  expect(shell.isMesh).toBe(true);
  expect(t.obj.visible).toBe(false);
  const dispose = vi.spyOn(shell.geometry, "dispose");
  t.pivot.position.z += 1;
  t.session.applyGumballPreview();
  expect(frames.size).toBe(1);
  t.session.cancelHandleDrag();
  expect(frames.size).toBe(0);
  expect(t.overlay.children).toHaveLength(0);
  expect(dispose).toHaveBeenCalledOnce();
  expect(t.obj.visible).toBe(true);
  expect(t.host.subObjectGroupRef.current!.visible).toBe(false);
  expect(t.host.faceMask.current).toBeNull();
  expect(write).not.toHaveBeenCalled();
});

it("settles the last face sample before a pointer release faster than the preview frame", () => {
  const t = scene(), sequence: string[] = [];
  vi.stubGlobal("requestAnimationFrame", () => 5);
  vi.stubGlobal("cancelAnimationFrame", () => sequence.push("clear"));
  const face = extractCoplanarFaceRegion(t.mesh, 0)!;
  t.host.subObjectRef.current = face;
  const handle = {kind:"extrude" as const, axisIndex:2, axisLocal:new THREE.Vector3(...face.normal)};
  t.host.callbacksRef.current = {
    onBeginPushPull(f, extrude, m) {
      const edit = beginPushPull(m, f, extrude);
      return {...edit, preview(distance) {sequence.push("preview:"+distance); return edit.preview(distance);}};
    },
    onSubObjectPushPullDrag(edit, distance, walls) {
      expect(edit.confirm(distance, t.mesh, face, walls).positions.length).toBeGreaterThan(0);
      sequence.push("commit:"+distance);
    },
  };
  t.session.startGumballDrag(handle, false, false);
  t.session.previewGumballExtrude(1, handle.axisLocal, true);
  t.session.previewGumballExtrude(2, handle.axisLocal, true);
  t.session.commitRhinoGumballDrag({handle, distance:2, axisWorld:handle.axisLocal, copy:false});
  expect(sequence).toEqual(["preview:2", "clear", "commit:2"]);
  expect(t.host.previewFrame.current).toBeNull();
});

it("drags a minted edge with the real pointer hit handle; no body write before final preview renders, and Escape discards a second drag",async()=>{
  const t=scene(),lease={documentId:"doc",revision:1};
  t.host.exactBinding.current={view:{...lease,unavailable:[],caches:[],undoDepth:1,redoDepth:0}};
  const pick={...lease,kind:"edge" as const,id:"rim",bodyId:"box"};
  const data={bodyId:"box",placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},positions:[],normals:[],indices:[],edges:[],triangleFaceIds:[],edgeSegmentIds:[]};
  const confirm=vi.fn(async()=>true),cancel=vi.fn(),preview=vi.fn(async(d:number|null)=>d?{distance:d,cache:data}:undefined);
  const arm=vi.fn(()=>({closed:false,preview,markRendered:()=>true,confirm,cancel}));
  let overlay:import("./exactSubGripDragV2").GripOverlayV2|undefined;
  t.host.paintGrip=v=>{overlay=v;};
  t.host.exactUi.current={exactSubPickV2:pick,onBeginExactSubGripV2:arm,hiddenMeshIds:[],hiddenCurveIds:[]};
  const {gumball,pointer,camera}=mountHandle(t);
  try {
    pointer("pointerdown",60);pointer("pointermove",100);
    await vi.waitFor(()=>expect(overlay).toBeDefined());
    expect(arm).toHaveBeenCalledWith(pick,[1,0,0]);
    expect(preview.mock.calls[0][0]).toBeCloseTo(1);
    const prior=overlay!;prior.rendered();expect(confirm).not.toHaveBeenCalled();
    pointer("pointermove",140);pointer("pointerup",140);
    prior.rendered();expect(confirm).not.toHaveBeenCalled();
    await vi.waitFor(()=>expect(overlay).not.toBe(prior));
    overlay!.rendered();
    await vi.waitFor(()=>expect(confirm).toHaveBeenCalledTimes(1));
    expect(confirm).toHaveBeenCalledWith(expect.objectContaining({distance:expect.closeTo(2,9)}));
    expect(t.commit).not.toHaveBeenCalled();
    t.host.pivotRef.current!.position.set(0,0,0);gumball.update(camera);
    pointer("pointerdown",60);pointer("pointermove",100);
    expect(arm).toHaveBeenCalledTimes(2);
    t.session.cancelHandleDrag();pointer("pointerup",100);
    expect(confirm).toHaveBeenCalledTimes(1);expect(t.commit).not.toHaveBeenCalled();
  }finally{gumball.dispose();}
});

function exactNumericGripFixture(kind:"face"|"edge"){
  const t=scene(),lease={documentId:"numeric-grip",revision:4};
  const pick={...lease,kind,id:kind==="face"?"f1":"e1",bodyId:"box"};
  const cache={bodyId:"box",placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[],normals:[],indices:[],edges:[],triangleFaceIds:[],edgeSegmentIds:[]};
  const confirm=vi.fn(async()=>true),cancel=vi.fn(),preview=vi.fn(async(d:number|null)=>d?{distance:d,cache}:undefined);
  const arm=vi.fn(()=>({closed:false,preview,markRendered:()=>true,confirm,cancel}));
  let overlay:import("./exactSubGripDragV2").GripOverlayV2|undefined;
  t.host.paintGrip=v=>{overlay=v;};
  t.host.exactBinding.current={view:{...lease,unavailable:[],caches:[],undoDepth:4,redoDepth:0}};
  t.host.exactUi.current={exactSubPickV2:pick,onBeginExactSubGripV2:arm,hiddenMeshIds:[],hiddenCurveIds:[]};
  const handle=mountHandle(t);
  const reset=()=>{
    handle.pivot.position.set(0,0,0);
    handle.pivot.quaternion.copy(kind==="face"?new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0,0,1),new THREE.Vector3(1,0,0)):new THREE.Quaternion());
    handle.gumball.setSubGripAxes(kind==="face"?4:1);
    handle.gumball.update(handle.camera);
  };
  reset();
  return {t,...handle,arm,confirm,cancel,preview,overlay:()=>overlay,reset};
}

it.each(["face","edge"] as const)("short-click exact %s grip accepts signed millimetres and commits once only after paint",async kind=>{
  const f=exactNumericGripFixture(kind);
  try{
    expect(f.gumball.pick(60,0)).toMatchObject({kind:"move",axisIndex:kind==="face"?2:0});
    f.pointer("pointerdown",60);f.pointer("pointerup",60);
    expect(f.arm).toHaveBeenCalledOnce();
    expect(f.t.host.gumballNumericRef.current?.handle.kind).toBe("move");
    expect(f.confirm).not.toHaveBeenCalled();
    const select=vi.fn();f.t.host.gumballNumericInputRef.current={select};
    f.t.session.applyGumballNumericInput("not a number");
    expect(select).toHaveBeenCalledOnce();
    expect(f.t.host.gumballNumericRef.current).not.toBeNull();
    f.t.session.applyGumballNumericInput("-250mm");
    await vi.waitFor(()=>expect(f.overlay()).toBeDefined());
    expect(f.preview).toHaveBeenLastCalledWith(-.25);
    expect(f.confirm).not.toHaveBeenCalled();
    f.overlay()!.rendered();await vi.waitFor(()=>expect(f.confirm).toHaveBeenCalledOnce());
    f.t.session.cancelGumballNumericInput();f.t.session.applyGumballNumericInput("3m");
    expect(f.confirm).toHaveBeenCalledOnce();expect(f.t.commit).not.toHaveBeenCalled();expect(f.owner.mode).toBe("idle");
  }finally{f.t.session.cancelHandleDrag();f.gumball.dispose();}
});
it.each(["face","edge"] as const)("cancels numeric exact %s grip, then fresh drag acquires a separate lease",async kind=>{
  const f=exactNumericGripFixture(kind);
  try{
    f.pointer("pointerdown",60);f.pointer("pointerup",60);
    expect(f.t.host.gumballNumericRef.current?.handle.kind).toBe("move");
    f.t.session.cancelGumballNumericInput();
    expect(f.t.host.gumballNumericRef.current).toBeNull();
    expect(f.cancel).toHaveBeenCalledOnce();expect(f.confirm).not.toHaveBeenCalled();
    f.reset();f.pointer("pointerdown",60);f.pointer("pointermove",100);f.pointer("pointerup",100);
    expect(f.arm).toHaveBeenCalledTimes(2);
    await vi.waitFor(()=>expect(f.overlay()).toBeDefined());
    f.overlay()!.rendered();await vi.waitFor(()=>expect(f.confirm).toHaveBeenCalledOnce());
    expect(f.preview.mock.calls[f.preview.mock.calls.length-1]?.[0]).toBeCloseTo(1);
    expect(f.t.commit).not.toHaveBeenCalled();
  }finally{f.t.session.cancelHandleDrag();f.gumball.dispose();}
});

it("exact extrude dot uses the pointer-down native lease for hover, signed numeric and drag; no fallback",()=>{
  const t=scene();
  const begin=vi.fn(), hover=vi.fn(), commit=vi.fn(()=>true), cancel=vi.fn(), legacy=vi.fn();
  const exact={snapshot:{},selection:{targets:[],bodies:[],curves:[]}} as unknown as NonNullable<typeof t.host.exactUi.current.exactGumballSelectionV2>;
  t.host.exactUi.current={...t.host.exactUi.current,exactGumballSelectionV2:exact,onBeginExactExtrudeV2:begin};
  begin.mockReturnValue({hover,commit,cancel,current:()=>true});
  t.host.callbacksRef.current.onGumballExtrude=legacy;
  const handle={kind:"extrude" as const,axisIndex:0,axisLocal:new THREE.Vector3(1,0,0)};
  t.session.startGumballDrag(handle,false,false);
  expect(begin).toHaveBeenCalledWith(exact,[1,0,0]);
  t.session.previewGumballExtrude(-2,axis,true);
  expect(hover).toHaveBeenLastCalledWith(-2);
  t.session.previewGumballExtrude(0,axis,false);
  t.session.openGumballNumericInput(handle,axis,50,40);
  expect(t.host.gumballNumericRef.current?.exactExtrusion).toBe(true);
  t.session.applyGumballNumericInput("-250mm");
  expect(commit).toHaveBeenCalledWith(-.25);
  t.session.cancelGumballNumericInput();
  expect(legacy).not.toHaveBeenCalled();
  t.session.startGumballDrag(handle,false,false);
  t.session.commitRhinoGumballDrag({handle,axisWorld:axis,distance:.003,copy:false});
  expect(commit).toHaveBeenLastCalledWith(.003);
  t.session.startGumballDrag(handle,false,false);
  t.session.openGumballNumericInput(handle,axis,50,40);
  t.session.cancelExactGumball();
  expect(cancel).toHaveBeenCalledOnce();
  t.session.commitRhinoGumballDrag({handle,axisWorld:axis,distance:5,copy:false});
  expect(commit).toHaveBeenCalledTimes(2);
  expect(legacy).not.toHaveBeenCalled();
});

it("physical non-Z exact extrude dot clicks for signed numeric and computes the actual drag release distance",()=>{
  const t=scene(),{gumball,owner,pointer,camera}=mountHandle(t);
  const hover=vi.fn(),commit=vi.fn((distance:number)=>Number.isFinite(distance)),cancel=vi.fn(),legacy=vi.fn();
  const begin=vi.fn(()=>({hover,commit,cancel,current:()=>true}));
  t.host.exactUi.current={...t.host.exactUi.current,exactGumballSelectionV2:{snapshot:{},selection:{targets:[],bodies:[],curves:[]}} as never,onBeginExactExtrudeV2:begin};
  t.host.callbacksRef.current.onGumballExtrude=legacy;
  try {
    gumball.setExactExtrudeAxes(7);gumball.update(camera);
    const x=gumball.root.getObjectByName("GumballExtrudeX")!.getWorldPosition(new THREE.Vector3()).project(camera).x*400;
    expect(gumball.pick(x,0)).toMatchObject({kind:"extrude",axisIndex:0});
    pointer("pointerdown",x);pointer("pointerup",x);
    expect(owner.mode).toBe("idle");expect(t.host.gumballNumericRef.current?.exactExtrusion).toBe(true);
    t.session.applyGumballNumericInput("-250mm");expect(commit).toHaveBeenLastCalledWith(-.25);
    pointer("pointerdown",x);pointer("pointermove",x+20);pointer("pointerup",x+40);
    expect(begin).toHaveBeenCalledTimes(2);
    expect(commit.mock.calls[1][0]).toBeCloseTo(1);
    expect(hover).toHaveBeenCalledWith(expect.closeTo(.5));
    expect(legacy).not.toHaveBeenCalled();
    pointer("pointerdown",x);pointer("pointermove",x+20);pointer("pointercancel",x+40);
    expect(cancel).toHaveBeenCalledOnce();expect(commit).toHaveBeenCalledTimes(2);
  } finally {t.session.cancelHandleDrag();gumball.dispose();}
});

function subExtractCache() {
  return {
    bodyId:"box",
    placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[[0,0,0],[2,0,0],[2,2,0]] as readonly (readonly [number,number,number])[],
    normals:[[0,0,1],[0,0,1],[0,0,1]] as readonly (readonly [number,number,number])[],
    indices:[0,1,2] as readonly number[],
    edges:[] as readonly (readonly [number,number,number])[],
    triangleFaceIds:["top"] as readonly string[],
    edgeSegmentIds:[] as readonly string[],
  };
}

it("Alt-drag on an exact face move arrow extracts copy with ghost preview and never starts PushPull",()=>{
  const t=scene(),lease={documentId:"doc-alt",revision:2};
  const pick={...lease,kind:"face" as const,id:"top",bodyId:"box"};
  const cache={...subExtractCache(),positions:[[0,0,0],[0,2,0],[0,2,2]] as readonly (readonly [number,number,number])[],normals:[[1,0,0],[1,0,0],[1,0,0]] as readonly (readonly [number,number,number])[]};
  const arm=vi.fn(),onExtract=vi.fn();
  const previewGroup=new THREE.Group();
  t.host.previewGroupRef.current=previewGroup;
  t.host.exactBinding.current={view:{...lease,unavailable:[],caches:[cache],undoDepth:2,redoDepth:0}};
  t.host.exactUi.current={exactSubPickV2:pick,onBeginExactSubGripV2:arm,onExtractExactSubobjectV2:onExtract,hiddenMeshIds:[],hiddenCurveIds:[]};
  const {gumball,pointer,camera,pivot}=mountHandle(t);
  try{
    pivot.position.set(0,0,0);
    pivot.quaternion.setFromUnitVectors(new THREE.Vector3(0,0,1),new THREE.Vector3(1,0,0));
    gumball.update(camera);
    pointer("pointerdown",60,{altKey:true});
    expect(arm).not.toHaveBeenCalled();
    expect(previewGroup.getObjectByName("sub_extract_ghost")).toBeDefined();
    pointer("pointermove",100,{altKey:true});
    expect(previewGroup.getObjectByName("sub_extract_ghost")).toBeDefined();
    pointer("pointerup",140,{altKey:true});
    expect(onExtract).toHaveBeenCalledTimes(1);
    expect(onExtract.mock.calls[0][0]).toBe(pick);
    expect(onExtract.mock.calls[0][1][0]).toBeCloseTo(2,6);
    expect(previewGroup.getObjectByName("sub_extract_ghost")).toBeUndefined();
  }finally{t.session.cancelHandleDrag();gumball.dispose();}
});

it("tapping Alt mid-drag on an exact face cancels PushPull lease and commits sub-object extract copy",()=>{
  const t=scene(),lease={documentId:"doc-tap-alt",revision:3};
  const pick={...lease,kind:"face" as const,id:"top",bodyId:"box"};
  const cache={...subExtractCache(),positions:[[0,0,0],[0,2,0],[0,2,2]] as readonly (readonly [number,number,number])[],normals:[[1,0,0],[1,0,0],[1,0,0]] as readonly (readonly [number,number,number])[]};
  const confirm=vi.fn(async()=>true),cancel=vi.fn(),preview=vi.fn(async(d:number|null)=>d?{distance:d,cache}:undefined);
  const arm=vi.fn(()=>({closed:false,preview,markRendered:()=>true,confirm,cancel}));
  const onExtract=vi.fn();
  t.host.paintGrip=vi.fn();
  t.host.previewGroupRef.current=new THREE.Group();
  t.host.exactBinding.current={view:{...lease,unavailable:[],caches:[cache],undoDepth:3,redoDepth:0}};
  t.host.exactUi.current={exactSubPickV2:pick,onBeginExactSubGripV2:arm,onExtractExactSubobjectV2:onExtract,hiddenMeshIds:[],hiddenCurveIds:[]};
  const {gumball,pointer,camera,pivot}=mountHandle(t);
  try{
    pivot.position.set(0,0,0);
    pivot.quaternion.setFromUnitVectors(new THREE.Vector3(0,0,1),new THREE.Vector3(1,0,0));
    gumball.update(camera);
    pointer("pointerdown",60);
    expect(arm).toHaveBeenCalledTimes(1);
    pointer("pointermove",100);
    expect(t.session.latchFaceCopy()).toBe(true);
    expect(cancel).toHaveBeenCalledTimes(1);
    expect(t.host.gumballCopyRef.current).toBe(true);
    pointer("pointermove",140,{altKey:true});
    pointer("pointerup",140,{altKey:true});
    expect(confirm).not.toHaveBeenCalled();
    expect(onExtract).toHaveBeenCalledTimes(1);
    expect(onExtract.mock.calls[0][0]).toBe(pick);
    expect(onExtract.mock.calls[0][1][0]).toBeCloseTo(2,6);
  }finally{t.session.cancelHandleDrag();gumball.dispose();}
});

it("Alt short-click on an exact face move arrow commits in-place copy instead of numeric input",()=>{
  const t=scene(),lease={documentId:"doc-alt-click",revision:5};
  const pick={...lease,kind:"face" as const,id:"top",bodyId:"box"};
  const cache={...subExtractCache(),positions:[[0,0,0],[0,2,0],[0,2,2]] as readonly (readonly [number,number,number])[],normals:[[1,0,0],[1,0,0],[1,0,0]] as readonly (readonly [number,number,number])[]};
  const onExtract=vi.fn();
  t.host.previewGroupRef.current=new THREE.Group();
  t.host.exactBinding.current={view:{...lease,unavailable:[],caches:[cache],undoDepth:5,redoDepth:0}};
  t.host.exactUi.current={exactSubPickV2:pick,onExtractExactSubobjectV2:onExtract,hiddenMeshIds:[],hiddenCurveIds:[]};
  const {gumball,pointer,camera,pivot}=mountHandle(t);
  try{
    pivot.position.set(0,0,0);
    pivot.quaternion.setFromUnitVectors(new THREE.Vector3(0,0,1),new THREE.Vector3(1,0,0));
    gumball.update(camera);
    pointer("pointerdown",60,{altKey:true});
    pointer("pointerup",60,{altKey:true});
    expect(t.host.gumballNumericRef.current).toBeNull();
    expect(onExtract).toHaveBeenCalledWith(pick,[0,0,0]);
  }finally{t.session.cancelHandleDrag();gumball.dispose();}
});

it("short-clicks a native vertex arrow, cancels or accepts engineering units, then Alt-copies the same ID in place",()=>{
  const t=scene(),lease={documentId:"vertex-actions",revision:6};
  const pick={...lease,kind:"vertex" as const,id:"authored-vertex",bodyId:"box"};
  const cache={...subExtractCache(),topologyVertices:[{id:pick.id,position:[0,0,0] as const}]};
  const transform=vi.fn(),extract=vi.fn();
  t.host.exactBinding.current={view:{...lease,unavailable:[],caches:[cache],undoDepth:1,redoDepth:0}};
  t.host.exactUi.current={exactSubPickV2:pick,onTransformExactSubobjectV2:transform,onExtractExactSubobjectV2:extract,hiddenMeshIds:[],hiddenCurveIds:[]};
  const {gumball,pointer}=mountHandle(t);
  try{
    const tap=()=>{pointer("pointerdown",60);pointer("pointerup",60);};
    tap();expect(t.host.gumballNumericRef.current?.handle.kind).toBe("move");
    t.session.cancelGumballNumericInput();expect(transform).not.toHaveBeenCalled();
    tap();t.session.applyGumballNumericInput("-250mm");t.session.cancelGumballNumericInput();
    expect(transform).toHaveBeenCalledTimes(1);
    expect(transform).toHaveBeenCalledWith(pick,expect.objectContaining({translate:[-.25,0,0]}));
    pointer("pointerdown",60,{altKey:true});
    const ghost=t.host.previewGroupRef.current?.getObjectByName("sub_extract_ghost");
    expect(ghost?.children[0]).toBeInstanceOf(THREE.Points);
    pointer("pointerup",60,{altKey:true});expect(extract).toHaveBeenCalledWith(pick,[0,0,0]);
    pointer("pointerdown",60);pointer("pointermove",100);pointer("pointerup",140);
    expect(transform.mock.calls[1][1].translate[0]).toBeCloseTo(2);
    expect(t.commit).not.toHaveBeenCalled();
  }finally{t.session.cancelHandleDrag();gumball.dispose();}
});

it("drags a native edge move arrow along ANY axis (including its tangent): live Rust grip when armed, generic subTransform fallback otherwise",async()=>{
  const t=scene(),lease={documentId:"edge-any-axis",revision:3};
  const pick={...lease,kind:"edge" as const,id:"beam-end",bodyId:"box"};
  const cache={...subExtractCache(),edgeSegmentIds:[pick.id],edges:[[0,0,0],[2,0,0]] as const};
  const transform=vi.fn();
  t.host.exactBinding.current={view:{...lease,unavailable:[],caches:[cache],undoDepth:1,redoDepth:0}};
  t.host.exactUi.current={exactSubPickV2:pick,onTransformExactSubobjectV2:transform,hiddenMeshIds:[],hiddenCurveIds:[]};
  const {gumball,pointer,camera}=mountHandle(t);
  try{
    // Without a host lease, dragging along the edge tangent still commits via subTransform.
    pointer("pointerdown",60);pointer("pointermove",100);pointer("pointerup",140);
    expect(transform).toHaveBeenCalledTimes(1);
    expect(transform).toHaveBeenCalledWith(pick,expect.objectContaining({translate:[expect.closeTo(2,9),0,0]}));
    expect(t.commit).not.toHaveBeenCalled();

    // With a host lease, the same arrow arms the live Rust preview instead.
    const confirm=vi.fn(async()=>true),cancel=vi.fn(),preview=vi.fn(async(d:number|null)=>d?{distance:d,cache}:undefined);
    const arm=vi.fn(()=>({closed:false,preview,markRendered:()=>true,confirm,cancel}));
    let overlay:import("./exactSubGripDragV2").GripOverlayV2|undefined;
    t.host.paintGrip=v=>{overlay=v;};
    t.host.exactUi.current={...t.host.exactUi.current,onBeginExactSubGripV2:arm};
    t.host.pivotRef.current!.position.set(0,0,0);gumball.update(camera);
    pointer("pointerdown",60);pointer("pointermove",100);
    expect(arm).toHaveBeenCalledWith(pick,[1,0,0]);
    expect(transform).toHaveBeenCalledTimes(1);
    return await vi.waitFor(()=>expect(overlay).toBeDefined()).then(async()=>{
      const prior=overlay!;
      pointer("pointerup",140);
      await vi.waitFor(()=>expect(overlay).not.toBe(prior));
      overlay!.rendered();
      await vi.waitFor(()=>expect(confirm).toHaveBeenCalledOnce());
      expect(transform).toHaveBeenCalledTimes(1);
      expect(t.commit).not.toHaveBeenCalled();
    });
  }finally{t.session.cancelHandleDrag();gumball.dispose();}
});

function exactNumericCurve(){
  const t=scene(),display=new KernelReadDisplay(),root=new THREE.Scene(),write=vi.fn(()=>true);
  const view:KernelReadProjectionV2={documentId:"numeric-curve",revision:1,undoDepth:1,redoDepth:0,unavailable:[],caches:[],
    curveCaches:[{entityId:"curve",representation:"line",placement:{origin:{x:3,y:0,z:0},
      x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},positions:[[0,0,0],[1,0,0]]}]};
  const selection={targets:[{kind:"entity" as const,id:"curve"}],bodies:[],curves:view.curveCaches!};
  t.host.kernelDisplayRef.current=display;t.host.exactBinding.current={view};
  t.host.exactUi.current={...t.host.exactUi.current,exactGumballSelectionV2:{snapshot:{view},selection},onBeginExactGumballV2:()=>write};
  root.add(display.group);display.sync(undefined,view);
  const original=display.group.children[0],gate=createQuadFrameGate(),unbind=bindGumballPreviewFrames(root,gate.afterNextDrawOpportunity);
  const open=(handle:typeof move|{kind:"rotate"|"scale";axisIndex:number;axisLocal:THREE.Vector3}=move)=>{
    t.session.startGumballDrag(handle,false,false);
    t.session.openGumballNumericInput(handle,handle.axisLocal,60,0);
    expect(t.host.gumballNumericRef.current?.preview).toBeTypeOf("function");
  };
  const frame=async()=>{
    gate.take(performance.now(),false);
    await Promise.resolve();await Promise.resolve();
  };
  return {t,display,root,write,original,open,frame,type:(text:string)=>t.host.gumballNumericRef.current?.preview?.(text),
    ghost:()=>root.getObjectByName("Exact Gumball preview"),
    dispose:()=>{t.session.cancelGumballNumericInput();unbind();display.dispose();}};
}

it("previews native whole-curve engineering distances live, then applies an already presented value immediately",async()=>{
  const f=exactNumericCurve();
  try{
    f.open();f.type("600mm");
    expect(f.ghost()?.matrix.elements[12]).toBeCloseTo(3.6);
    expect(f.original.matrix.elements[12]).toBeCloseTo(3);
    expect(f.t.pivot.position.x).toBe(0);
    expect(f.write).not.toHaveBeenCalled();
    await f.frame();
    f.t.session.applyGumballNumericInput("0.6m");
    expect(f.write).toHaveBeenCalledOnce();
    expect(f.write).toHaveBeenCalledWith(expect.objectContaining({translate:[.6,0,0]}));
    expect(f.ghost()).toBeUndefined();
  }finally{f.dispose();}
});

it("freezes the final numeric value and submits once on the next real draw opportunity",async()=>{
  const f=exactNumericCurve();
  try{
    f.open();f.type("2");await f.frame();
    f.type("3");
    f.t.session.applyGumballNumericInput("3");
    f.t.session.applyGumballNumericInput("9");
    f.type("9");
    expect(f.ghost()?.matrix.elements[12]).toBeCloseTo(6);
    expect(f.write).not.toHaveBeenCalled();
    await f.frame();
    expect(f.write).toHaveBeenCalledOnce();
    expect(f.write).toHaveBeenCalledWith(expect.objectContaining({translate:[3,0,0]}));
  }finally{f.dispose();}
});

it("cancels a submitted but still unpainted numeric transform without a native write",async()=>{
  const f=exactNumericCurve();
  try{
    f.open();f.type("3");f.t.session.applyGumballNumericInput("3");
    f.t.session.cancelGumballNumericInput();await f.frame();
    expect(f.ghost()).toBeUndefined();
    expect(f.write).not.toHaveBeenCalled();
    expect(f.original.matrix.elements[12]).toBe(3);
  }finally{f.dispose();}
});

it.each([["rotate","45"],["scale","2"]] as const)("shows an exact %s pose before the first native write",async(kind,value)=>{
  const f=exactNumericCurve();
  try{
    const z=new THREE.Vector3(0,0,1);
    f.open(kind==="rotate"?{kind,axisIndex:2,axisLocal:z}:{kind,axisIndex:0,axisLocal:axis});
    f.type(value);
    const position=f.ghost()?.matrix.elements.slice(12,15);
    if(kind==="rotate")expect(position).toEqual([expect.closeTo(3/Math.sqrt(2)),expect.closeTo(3/Math.sqrt(2)),0]);
    else expect(position).toEqual([6,0,0]);
    expect(f.write).not.toHaveBeenCalled();
    f.t.session.applyGumballNumericInput(value);await f.frame();expect(f.write).toHaveBeenCalledOnce();
  }finally{f.dispose();}
});

it.each(["face","edge","vertex"] as const)("keeps the %s highlight when the committed grip revision arrives before preview cleanup", async kind=>{
  const t=scene(),display=new KernelReadDisplay(),renderScene=new THREE.Scene();
  renderScene.add(display.group);
  const cache={bodyId:"box",placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[[0,0,0],[1,0,0],[0,1,0]] as [number,number,number][],
    normals:[[0,0,1],[0,0,1],[0,0,1]] as [number,number,number][],indices:[0,1,2],
    edges:[[0,0,0],[1,0,0]] as [number,number,number][],triangleFaceIds:["f1"],edgeSegmentIds:["e1"],
    topologyVertices:[{id:"v1",position:[0,0,0] as const}]};
  const before:KernelReadProjectionV2={documentId:"grip-highlight",revision:1,caches:[cache],undoDepth:1,redoDepth:0,unavailable:[]};
  let current=before;
  const bind=(view:KernelReadProjectionV2)=>{
    const base=bindKernelViewportV2(view,()=>current);
    return {...base,...bindExactSubobjectEditV2(base,()=>current),picked:vi.fn(),curve:{readLease:()=>current,picked:vi.fn()}};
  };
  let binding=bind(before);
  display.sync(undefined,before);
  const pick=binding.resolve(cache,kind,0)!;
  display.setExactSelectionV2(before,pick,undefined,"subObject");
  const highlight=()=>display.group.getObjectByName("exact-selected-"+kind);
  expect(highlight()).toBeDefined();
  let resolveCommit!:(accepted:boolean)=>void;
  const confirmed=new Promise<boolean>(resolve=>{resolveCommit=resolve;});
  const moved={...cache,placement:{...cache.placement,origin:{x:2,y:0,z:0}}};
  const confirm=vi.fn(()=>confirmed),preview=vi.fn(async(distance:number|null)=>distance?{distance,cache:moved}:undefined);
  let overlay:import("./exactSubGripDragV2").GripOverlayV2|undefined;
  t.host.exactBinding.current=binding;
  t.host.exactUi.current={exactSubPickV2:pick,hiddenMeshIds:[],hiddenCurveIds:[],
    onBeginExactSubGripV2:()=>({closed:false,preview,markRendered:()=>true,confirm,cancel:vi.fn()})};
  t.host.paintGrip=value=>{overlay=value;};
  const {gumball,pointer,camera}=mountHandle(t);
  let cleanup:ReturnType<typeof mountExactGripPreview>;
  try{
    pointer("pointerdown",60);pointer("pointermove",140);pointer("pointerup",140);
    await vi.waitFor(()=>expect(overlay).toBeDefined());
    const pending=overlay!;
    cleanup=mountExactGripPreview(renderScene,display,before,pending,vi.fn());
    expect(cleanup).toBeTypeOf("function");
    pending.rendered();
    await vi.waitFor(()=>expect(confirm).toHaveBeenCalledOnce());
    // The commit's read projection publishes while the preview confirm promise
    // is still pending. React remounts effects for the new revision first.
    cleanup!();cleanup=undefined;
    current={...before,revision:2,undoDepth:2,caches:[moved]};
    binding=bind(current);
    display.sync(undefined,current);
    const rebound=display.rebindEditedSelectionV2(binding,{target:current,roots:{bodies:[],curves:[],points:[]},
      subObjects:[pick]},()=>true,()=>true)!.subObjects[0];
    expect(binding.owns(rebound)).toBe(true);
    expect(binding.ownsBody(rebound)).toBe(false);
    cleanup=mountExactGripPreview(renderScene,display,current,pending,vi.fn());
    display.setExactSelectionV2(current,rebound,undefined,"subObject");
    expect(highlight()).toBeDefined();

    expect(highlight()!.parent!.parent!.matrix.elements[12]).toBe(2);
    expect(cleanup).toBeUndefined();
    resolveCommit(true);
    await vi.waitFor(()=>expect(overlay).toBeUndefined());
    expect(highlight()).toBeDefined();
    // A second drag uses the rebound native pick and the new source projection.
    // Cancellation leaves that selection intact.
    t.host.exactBinding.current=binding;
    t.host.exactUi.current={...t.host.exactUi.current,exactSubPickV2:rebound};
    t.host.pivotRef.current!.position.set(0,0,0);
    gumball.update(camera);
    pointer("pointerdown",60);pointer("pointermove",100);
    await vi.waitFor(()=>expect(overlay?.sourceView).toBe(current));
    cleanup=mountExactGripPreview(renderScene,display,current,overlay!,vi.fn());
    expect(cleanup).toBeTypeOf("function");
    t.session.cancelHandleDrag();
    cleanup!();cleanup=undefined;
    expect(highlight()).toBeDefined();
    expect(confirm).toHaveBeenCalledOnce();
    expect(t.commit).not.toHaveBeenCalled();
  }finally{resolveCommit(false);cleanup?.();gumball.dispose();display.dispose();}
});