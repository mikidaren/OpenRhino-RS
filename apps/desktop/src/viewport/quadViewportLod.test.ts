import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { applySceneLodAndCulling, QUALITY_PRESETS } from "./graphicsQuality";

describe("multi-pane LOD visibility", () => {
  it("does not hide a model visible in a different pane", () => {
    const first = new THREE.PerspectiveCamera(45, 1, .1, 100);
    first.position.set(0,0,10);
    first.lookAt(0,0,0);
    const nearby = new THREE.OrthographicCamera(-10,10,10,-10,.1,100);
    nearby.position.set(40,0,10);
    nearby.lookAt(40,0,0);
    const root=new THREE.Group();
    const inOther = new THREE.Mesh(new THREE.BoxGeometry(1,1,1));
    const outsideBoth = new THREE.Mesh(new THREE.BoxGeometry(1,1,1));
    inOther.position.set(40,0,0);
    outsideBoth.position.set(80,0,0);
    root.add(inOther,outsideBoth);
    const stats=applySceneLodAndCulling(root,first,420,QUALITY_PRESETS.high,undefined,
      [{camera:nearby,viewportHeightPx:420}]);
    expect(inOther.visible).toBe(true);
    expect(outsideBoth.visible).toBe(false);
    expect(stats.culledSmall).toBe(1);
  });
  it("still applies normal single-view culling with no additional panes", () => {
    const camera=new THREE.PerspectiveCamera(45,1,.1,100);
    camera.position.set(0,0,10);
    camera.lookAt(0,0,0);
    const root=new THREE.Group();
    const model=new THREE.Mesh(new THREE.BoxGeometry(1,1,1));
    model.position.set(40,0,0);root.add(model);
    applySceneLodAndCulling(root,camera,420,QUALITY_PRESETS.high);
    expect(model.visible).toBe(false);
  });
});
