import * as THREE from "three";
import { describe, expect, it } from "vitest";
import { DEFAULT_AIDS } from "../app/constants";
import type { CameraPreset, CurveData } from "../types/blueprint";
import { buildSnapCandidates, findOsnapHit, paneRectForLayout, type FindOsnapHitContext } from "./osnap";
import { FOUR_PRESETS, presetDirection, presetUp } from "./constants";
import { prepareSnapPointIndex, visitSnapPointAperture } from "./snapPointIndex";

function line(id: string, a: [number, number, number], b: [number, number, number]): CurveData {
  return {id, kind:"Line", closed:false, points:[a,b].map(([x,y,z]) => ({x,y,z}))};
}
const target = [1,2,3] as const;
const distractions = Array.from({length:50_000}, (_, i) => {
  const x = 6 + (i % 250) * 0.2;
  const y = 7 + Math.floor(i / 250) * 0.2;
  const z = 9 + (i % 23) * 0.2;
  return line(`far_${i}`, [x,y,z], [x,y,z+.01]);
});

function scene(preset: CameraPreset, zoom: number, center: readonly [number,number,number] = target) {
  const aim = new THREE.Vector3(...center);
  const camera = preset === "perspective"
    ? new THREE.PerspectiveCamera(55, 1, .01, 100)
    : new THREE.OrthographicCamera(-5, 5, 5, -5, .01, 100);
  camera.position.copy(aim).addScaledVector(presetDirection(preset), 18);
  camera.up.copy(presetUp(preset));
  camera.lookAt(aim);
  camera.zoom = zoom;
  return {camera, target:aim};
}

const rect = {left:37, top:82, width:1200, height:1000};
function context(curves: CurveData[], hidden = new Set<string>()): FindOsnapHitContext {
  return {
    aids:{...DEFAULT_AIDS, osnap:true, osnapFilters:{
      end:true, near:false, point:false, mid:false, cen:false, int:false, perp:false, tan:false, quad:false, grid:false,
    }},
    panes:new Map(),
    canvasWrapEl:{getBoundingClientRect:() => rect} as HTMLDivElement,
    layout:"single",
    options:undefined,
    snapCandidates:buildSnapCandidates([], curves, new Set(), hidden),
  };
}
function pick(ctx: FindOsnapHitContext, preset: CameraPreset, dx = 0, dy = 0) {
  const pane = paneRectForLayout(ctx.layout, preset, rect.width, rect.height);
  return findOsnapHit(rect.left + pane.left + pane.width / 2 + dx, rect.top + pane.top + pane.height / 2 + dy, preset, ctx);
}

describe("dense discrete osnap candidates", () => {
  it.each([false,true])("keeps a target among 50,000 unrelated lines across draw order, panes and zoom (reverse=%s)", reverse => {
    const targetLine = line("target", [...target], [2,4,6]);
    const curves = [...distractions,targetLine];
    if (reverse) curves.reverse();
    const ctx = context(curves);
    for (const layout of ["single","4view"] as const) {
      ctx.layout = layout;
      for (const preset of FOUR_PRESETS) {
        const pane = scene(preset, 0.5);
        ctx.panes.set(preset,pane);
        for (const zoom of [0.5,1,5]) {
          pane.camera.zoom = zoom;
          expect(pick(ctx,preset)).toMatchObject({kind:"End", point:target});
        }
        expect(pick(ctx,preset,-20,-20)).toBeNull();
      }
    }
  });

  it("respects hidden sources, changed camera position, and a late local midpoint", () => {
    const visible = line("visible", [0,2,3], [2,2,3]);
    const hidden = line("hidden", [1,2,3.01], [2,2,3.01]);
    const ctx = context([...distractions.slice(0,1400),visible,hidden], new Set(["hidden"]));
    const pane = scene("top", 1, [6,7,9]);
    ctx.panes.set("top", pane);
    expect(pick(ctx,"top")).not.toBeNull();
    pane.target.set(...target);
    pane.camera.position.set(1,2,21);
    pane.camera.lookAt(pane.target);
    expect(pick(ctx,"top")).toBeNull();
    ctx.aids.osnapFilters = {...ctx.aids.osnapFilters!, end:false, mid:true};
    expect(pick(ctx,"top")).toMatchObject({kind:"Mid",point:target});
  });

  it("ranks a late candidate over more than 1,100 earlier candidates inside the aperture", () => {
    const ring = Array.from({length:1200}, (_, i) => {
      const dx = .07 + i * .000001;
      return line(`ring_${i}`, [1+dx,2,3], [1+dx,2.02,3]);
    });
    const ctx = context([...ring,line("target",[...target],[2,4,6])]);
    ctx.panes.set("top",scene("top",1));
    expect(pick(ctx,"top")).toMatchObject({kind:"End",point:target});
  });

  it("only visits local leaf points after camera motion on the 50,000-line geometry", () => {
    const ctx = context([...distractions,line("target",[...target],[2,4,6])]);
    const preset = "top";
    const pane = scene(preset,1);
    ctx.panes.set(preset,pane);
    const view = paneRectForLayout("single",preset,rect.width,rect.height);
    expect(ctx.snapCandidates.length).toBeGreaterThan(200_000);
    for (const zoom of [0.5,1,5]) {
      pane.camera.zoom = zoom;
      // Production updates both matrices before the query.
      expect(pick(ctx,preset)?.point).toEqual(target);
      let visits = 0;
      visitSnapPointAperture(ctx.snapCandidates,pane.camera,view,600,500,14,() => {visits++;});
      expect(visits).toBeGreaterThan(0);
      expect(visits).toBeLessThan(64);
    }
  });

  it.each([false,true])("matches the unindexed result at the circular and pane boundaries (perspective=%s)", perspective => {
    const preset = perspective ? "perspective" : "top";
    const aim = new THREE.Vector3(1e8,-1e8,0);
    const camera = perspective
      ? new THREE.PerspectiveCamera(90,1,1,100)
      : new THREE.OrthographicCamera(-5,5,5,-5,1,100);
    camera.position.set(aim.x,aim.y,5);
    camera.lookAt(aim);
    camera.updateMatrixWorld();
    camera.updateProjectionMatrix();
    const presetPane = paneRectForLayout("4view",preset,rect.width,rect.height);
    const fromNdc = (x:number, y:number,z:number) => ({kind:"End" as const,point:new THREE.Vector3(x,y,z).unproject(camera).toArray()});
    const nearEdge = fromNdc(-1+8/presetPane.width,0,0);
    const adjacent = fromNdc(-1-1/presetPane.width,0,0);
    const onAperture = fromNdc(2*13.98/presetPane.width,0,0);
    const corner = fromNdc(2*11/presetPane.width,2*11/presetPane.height,0);
    const behind = {kind:"End" as const,point:[aim.x,aim.y,6] as [number,number,number]};
    const ctx = context([]);
    ctx.layout = "4view";
    ctx.panes.set(preset,{camera,target:aim});
    // Scatter distant points in the same clip depth. Indexed and unindexed
    // contexts differ only in whether the BVH has been prepared.
    const scenePoints = [...Array.from({length:400}, (_,i) => fromNdc(-.9 + i/250,.7,0)),
      nearEdge,adjacent,onAperture,corner,behind];
    const pointer = [[0,0],[-presetPane.width/2+1,0],[0,15]] as const;
    ctx.snapCandidates = scenePoints;
    const flat = pointer.map(([x,y]) => pick(ctx,preset,x,y));
    expect(flat.map(hit => hit?.point)).toEqual([onAperture.point,nearEdge.point,undefined]);
    prepareSnapPointIndex(scenePoints);
    expect(pointer.map(([x,y]) => pick(ctx,preset,x,y))).toEqual(flat);
  });
});
