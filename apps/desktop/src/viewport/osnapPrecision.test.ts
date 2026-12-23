import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { DEFAULT_AIDS } from "../app/constants";
import type { CurveData } from "../types/blueprint";
import { buildSnapCandidates, commandDrawingFrame, findOsnapHit, type SnapSegment } from "./osnap";
import { WORLD_TOP_CPLANE } from "./cplane";
import type { InteractiveSessionState } from "../types/blueprint";

function line(id: string, x: number, z = 0): CurveData {
  return { id, kind: "Line", closed: false, points: [{ x, y: 0, z }, { x, y: 1, z }] };
}

function pick(curves: CurveData[], cursorX: number, halfWidth: number) {
  const camera = new THREE.OrthographicCamera(-halfWidth, halfWidth, halfWidth, -halfWidth, 0.1, 100);
  camera.position.z = 10;
  return findOsnapHit(cursorX, 500, "top", {
    aids: { ...DEFAULT_AIDS, osnap: true },
    panes: new Map([["top", { camera, target: new THREE.Vector3() }]]),
    canvasWrapEl: { getBoundingClientRect: () => ({ left: 0, top: 0, width: 1000, height: 1000 }) } as HTMLDivElement,
    layout: "single",
    options: undefined,
    snapCandidates: buildSnapCandidates([], curves, new Set()),
  });
}

describe("precise object snaps on parallel linework", () => {
  it("retains distinct 0.4 mm details in metres, not duplicate or hidden curves", () => {
    const curves = [line("a", 0), line("b", 0.0004), line("copy", 0), line("hidden", 0.0003)];
    const candidates = buildSnapCandidates([], curves, new Set(), new Set(["hidden"]));
    expect(candidates.filter(c => c.kind === "End")).toHaveLength(4);
    expect(candidates.filter(c => c.kind === "Mid")).toHaveLength(2);
    expect(pick(curves.slice(0, 2), 520, 0.01)).toMatchObject({ kind: "End", point: [0.0004, 0, 0] });
  });

  it("does not penalize the exact cursor hit for being farther from the centre on the same plane", () => {
    expect(pick([line("centre", 0), line("edge", 0.004)], 504, 0.5))
      .toMatchObject({ kind: "End", point: [0.004, 0, 0] });
  });

  it("still prefers the front endpoint when two depths coincide on screen", () => {
    expect(pick([line("back", 0), line("front", 0, 0.5)], 500, 0.5))
      .toMatchObject({ kind: "End", point: [0, 0, 0.5] });
  });
});

it("keeps drawing order at the Near 64-segment cutoff but admits a later closer segment", () => {
  const camera = new THREE.OrthographicCamera(-50, 50, 50, -50, 0.1, 100);
  camera.position.z = 10;
  const segment = (x: number, z: number): SnapSegment => ({
    a: [x, -1, z], b: [x, 1, z], closedCurve: false,
  });
  // Equal ray distances (1 unit from cursor ray); a tie must not displace an earlier entry,
  // while a later closer segment must replace it.
  const snapSegments = [...Array.from({ length: 64 }, () => segment(1, 0)), segment(-1, -1)];
  const near = () => findOsnapHit(500, 500, "top", {
    aids: { ...DEFAULT_AIDS, osnap: true, osnapFilters: { ...DEFAULT_AIDS.osnapFilters, near: true } },
    panes: new Map([["top", { camera, target: new THREE.Vector3() }]]),
    canvasWrapEl: { getBoundingClientRect: () => ({ left: 0, top: 0, width: 1000, height: 1000 }) } as HTMLDivElement,
    layout: "single", options: undefined, snapCandidates: [], snapSegments,
  });
  expect(near()).toMatchObject({ kind: "Near", point: [1, 0, 0] });
  snapSegments.push(segment(0, -0.5));
  expect(near()).toMatchObject({ kind: "Near", point: [0, 0, -0.5] });
});

function pickIntersection(lines: SnapSegment[], center:[number,number,number]=[0,0,0], halfWidth=10) {
  const camera=new THREE.OrthographicCamera(-halfWidth,halfWidth,halfWidth,-halfWidth,.1,100);
  camera.position.set(center[0],center[1],center[2]+10);
  return findOsnapHit(500,500,"top",{
    aids:{...DEFAULT_AIDS, osnap:true,osnapFilters:{end:false,near:false,point:false,mid:false,cen:false,int:true,perp:false,tan:false,quad:false,grid:false}},
    panes:new Map([["top",{camera,target:new THREE.Vector3(...center)}]]),
    canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:1000,height:1000})} as HTMLDivElement,
    layout:"single",options:undefined,snapCandidates:[],snapSegments:lines,
  });
}
it("only snaps Int to a real 3D crossing, never screen-overlap of different floors",()=>{
  const a:SnapSegment={a:[-5,0,0],b:[5,0,0],closedCurve:false};
  const b:SnapSegment={a:[0,-5,2],b:[0,5,2],closedCurve:false};
  expect(pickIntersection([a,b])).toBeNull();
  expect(pickIntersection([a,{...b,a:[0,-5,.0004],b:[0,5,.0004]}], [0,0,0],1e3)).toBeNull();
  expect(pickIntersection([a,{...b,a:[.00390625,-5,0],b:[.00390625,5,0]}])).toMatchObject({kind:"Int",point:[.00390625,0,0]});
  expect(pickIntersection([a,{...b,a:[0,.002,0],b:[0,5,0]}])).toBeNull(); // supporting lines meet; finite edges do not
});
it("keeps small and surveyed exact angled crossings without snapping nearly parallel overlap",()=>{
  const center:[number,number,number]=[40000000,-20000000,3];
  const a:SnapSegment={a:[center[0]-.012,center[1]-.005,3],b:[center[0]+.012,center[1]+.005,3],closedCurve:false};
  const b:SnapSegment={a:[center[0]-.01,center[1]+.007,3],b:[center[0]+.01,center[1]-.007,3],closedCurve:false};
  expect(pickIntersection([a,b],center,.03)).toMatchObject({kind:"Int",point:center});
  expect(pickIntersection([a,{...b,a:[a.a[0],a.a[1]+.002,3],b:[a.b[0],a.b[1]+.002,3]}],center,.03)).toBeNull();
});

it("lets anyPane transform sessions resolve elevation planes instead of flattening to Z=0",()=>{
  const session:InteractiveSessionState={
    commandName:"Rotate",stepIndex:0,prompt:"",options:{},pickedPoints:[],
    pickConstraint:{kind:"cplane"},canFinishWithEnter:false,selectedTargetIds:[],sourceCurve:null,
    viewportPointFrame:{plane:WORLD_TOP_CPLANE,preset:"perspective",anyPane:true,basePlane:WORLD_TOP_CPLANE},
  };
  expect(commandDrawingFrame("front",session,WORLD_TOP_CPLANE)).toBeUndefined();
  expect(commandDrawingFrame("right",session,WORLD_TOP_CPLANE)).toBeUndefined();
  expect(commandDrawingFrame("top",session,WORLD_TOP_CPLANE)).toBe(WORLD_TOP_CPLANE);
  expect(commandDrawingFrame("perspective",session,WORLD_TOP_CPLANE)).toBe(WORLD_TOP_CPLANE);
});
