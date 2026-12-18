import { describe, expect, it } from "vitest";
import * as THREE from "three";
import type { CameraPreset } from "../types/blueprint";
import type { PaneState } from "./cameraController";
import { computeModelBox, fitAllPanes } from "./cameraFitting";
import { committedWorldFitBounds, type CommittedFitGeometry } from "./committedWorldFitBounds";

const placed: CommittedFitGeometry = {
  placement: {
    origin: {x:40_000_000,y:-5_000_000,z:0},
    x_axis: {x:0,y:1,z:0},
    y_axis: {x:-1,y:0,z:0},
    normal: {x:0,y:0,z:1},
  },
  positions: [[0,0,0],[.25,.125,1]],
  edges: [[0,0,-.25],[0,0,0]],
};

function pane(preset: CameraPreset): PaneState {
  const camera = preset === "perspective"
    ? new THREE.PerspectiveCamera(45, 1.5, 0.1, 5000)
    : new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 5000);
  const controls = {
    target: new THREE.Vector3(), update() {}, minDistance: .5,
  } as unknown as PaneState["controls"];
  return {preset, camera, target: new THREE.Vector3(), controls, viewHeight: 100};
}

describe("committed kernel renderer framing", () => {
  it("applies a rigid local basis once and retains a 125 mm span at 40,000 km", () => {
    const b=committedWorldFitBounds([placed])!;
    expect(b.min.toArray()).toEqual([39_999_999.875,-5_000_000,-.25]);
    expect(b.max.toArray()).toEqual([40_000_000,-4_999_999.75,1]);
    expect(b.max.x-b.min.x).toBe(.125);
  });

  it("unions world-space curve points without applying a body transform", () => {
    const curve: CommittedFitGeometry = {positions:[[40_000_000.25,-5_000_000,-.5]]};
    const b=committedWorldFitBounds([placed,curve])!;
    expect(b.min.toArray()).toEqual([39_999_999.875,-5_000_000,-.5]);
    expect(b.max.toArray()).toEqual([40_000_000.25,-4_999_999.75,1]);
  });

  it("skips an invalid whole part and reports no window for empty reads", () => {
    const invalid: CommittedFitGeometry = {positions:[[1e18,1e18,1e18],[Infinity,0,0]]};
    const overflow: CommittedFitGeometry = {
      positions:[[0,0,0],[Number.MAX_VALUE,0,0]],
      placement:{...placed.placement!,origin:{x:0,y:Number.MAX_VALUE,z:0}},
    };
    const b=committedWorldFitBounds([invalid,overflow,placed]);
    expect(b).toEqual(committedWorldFitBounds([placed]));
    expect(committedWorldFitBounds([invalid,overflow,{positions:[]}])).toBeNull();
  });

  it("unions exact, transformed ordinary, and optional CAD bounds without altering inputs", () => {
    const ordinary = new THREE.Group();
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(2,4,6),new THREE.MeshBasicMaterial());
    ordinary.position.set(-10,2,1);
    ordinary.add(mesh);
    const cad = new THREE.Box3(new THREE.Vector3(-20,-8,-6),new THREE.Vector3(100,9,8));
    const exact = committedWorldFitBounds([{positions:[[11,12,13],[20,22,24]]}])!;
    expect(computeModelBox(ordinary,true,cad,exact)?.min.toArray()).toEqual([-20,-8,-6]);
    expect(computeModelBox(ordinary,true,cad,exact)?.max.toArray()).toEqual([100,22,24]);
    expect(computeModelBox(ordinary,false,cad,exact)?.min.toArray()).toEqual([-11,0,-2]);
    expect(computeModelBox(ordinary,false,cad,exact)?.max.toArray()).toEqual([20,22,24]);
    expect(exact.min.toArray()).toEqual([11,12,13]);
    expect(cad.max.toArray()).toEqual([100,9,8]);
    expect(computeModelBox(null,false,null,exact)).toEqual(exact);
    expect(computeModelBox(null,false)).toBeNull();
    const invalidBox=new THREE.Box3(new THREE.Vector3(0,0,0),new THREE.Vector3(Infinity,1,1));
    expect(computeModelBox(null,false,null,invalidBox)).toBeNull();
    mesh.geometry.dispose();
    mesh.material.dispose();
  });

  it("frames exact-only geometry in just the active pane or in all four panes", () => {
    const panes = new Map<CameraPreset, PaneState>(
      (["perspective","top","front","right"] as const).map(p=>[p,pane(p)] as const),
    );
    const exactBounds = committedWorldFitBounds([placed])!;
    const center = exactBounds.getCenter(new THREE.Vector3()).toArray();
    const view = {panes, activePreset:"top" as const, containerW:800, containerH:600};
    fitAllPanes({...view,layout:"single"}, {model:null,exactBounds}, true);
    expect(panes.get("top")!.target.toArray()).toEqual(center);
    expect(panes.get("front")!.target.toArray()).toEqual([0,0,0]);
    fitAllPanes({...view,layout:"4view"}, {model:null,exactBounds}, true);
    for (const p of panes.values()) {
      expect(p.target.toArray()).toEqual(center);
      expect(Number.isFinite(p.camera.position.length())).toBe(true);
    }
  });
});
