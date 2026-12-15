import { expect, it } from "vitest";
import * as T from "three";
import { createSunOrbitReuse } from "./sunOrbit";

function fixture() {
  const model = new T.Group(), scene = new T.Scene();
  const sun = new T.DirectionalLight();
  sun.castShadow = true;
  scene.add(model, sun, sun.target);
  const camera = new T.PerspectiveCamera(45,1,.1,300);
  const object = new T.Mesh(new T.BoxGeometry(),new T.MeshStandardMaterial());
  object.castShadow = true;
  model.add(object);
  const lease = { key:{}, camera, sun, model, records:[{object}] };
  const pass = createSunOrbitReuse(), eager: boolean[] = [];
  const draw = () => {
    eager.push(sun.shadow.autoUpdate || sun.shadow.needsUpdate);
    if (eager[eager.length-1]) {
      sun.shadow.map ??= new T.WebGLRenderTarget();
      sun.shadow.needsUpdate = false;
    }
  };
  return { model, sun, camera, object, lease, pass, eager, draw };
}

it("warms once and reuses through camera-only orbit; never leaves shadow flags frozen", () => {
  const f = fixture();
  f.pass.render(f.lease, f.draw);
  f.camera.position.set(15,-25,20);
  f.camera.lookAt(0,0,0);
  f.pass.render(f.lease, f.draw);
  expect(f.eager).toEqual([true,false]);
  expect(f.sun.shadow.autoUpdate).toBe(true);
  f.pass.render(undefined,f.draw);
  f.pass.render(f.lease,f.draw);
  expect(f.eager).toEqual([true,false,true,true]);
});

it("invalidates map replacement, light-space changes, flags or context", () => {
  const f=fixture();
  f.pass.render(f.lease,f.draw);
  for (const change of [
    () => { f.sun.position.x = 3; },
    () => { f.sun.target.position.y = 5; },
    () => { f.sun.shadow.camera.zoom = 2; f.sun.shadow.camera.updateProjectionMatrix(); },
    () => { f.sun.shadow.camera.up.set(0,0,1); },
    () => { f.sun.shadow.mapSize.x = 1024; },
    () => { f.sun.shadow.map = new T.WebGLRenderTarget(); },
    () => { f.camera.layers.enable(3); },
    () => { f.sun.shadow.needsUpdate = true; },
    () => { f.pass.invalidate(); },
  ]) {
    change();
    f.pass.render(f.lease,f.draw);
    f.pass.render(f.lease,f.draw);
    expect(f.eager.slice(-2)).toEqual([true,false]);
  }
});

it("rebakes for caster visibility, shadow classes and dirty buffer versions", () => {
  const f=fixture();
  f.pass.render(f.lease,f.draw);
  for (const change of [
    () => { f.object.visible = false; },
    () => { f.object.visible = true; f.object.castShadow = false; },
    () => { f.object.castShadow = true; f.object.layers.enable(2); },
    () => { f.object.material.side = T.DoubleSide; },
    () => { f.object.geometry.getAttribute("position").needsUpdate = true; },
    () => { f.object.geometry.getIndex()!.needsUpdate = true; },
    () => { f.lease.key = {}; },
  ]) {
    change();
    f.pass.render(f.lease,f.draw);
    expect(f.eager[f.eager.length-1]).toBe(true);
  }
  f.object.position.y=4;
  f.pass.render(f.lease,f.draw);
  f.pass.render(f.lease,f.draw);
  expect(f.eager.slice(-2)).toEqual([true,true]);
});

it("restores flags and invalidates a previously warmed map on failed draw", () => {
  const f=fixture();
  f.pass.render(f.lease,f.draw);
  expect(() => f.pass.render(f.lease, () => {
    expect(f.sun.shadow.autoUpdate).toBe(false);
    throw Error("render failed");
  })).toThrow("render failed");
  expect(f.sun.shadow.autoUpdate).toBe(true);
  f.pass.render(f.lease,f.draw);
  expect(f.eager).toEqual([true,true]);
});

it("does not keep a map warmed by a draw invalidated while rendering", () => {
  const f = fixture();
  f.pass.render(f.lease, () => { f.draw(); f.pass.invalidate(); });
  f.pass.render(f.lease,f.draw);
  f.pass.render(f.lease,f.draw);
  expect(f.eager).toEqual([true,true,false]);
});

it("leaves textured or custom-depth casters on the eager path", () => {
  const f=fixture();
  f.pass.render(f.lease,f.draw);
  f.object.material.alphaMap=new T.Texture();
  f.pass.render(f.lease,f.draw);
  f.pass.render(f.lease,f.draw);
  expect(f.eager).toEqual([true,true,true]);
  f.object.material.alphaMap=null;
  f.object.customDepthMaterial=new T.MeshDepthMaterial();
  f.pass.render(f.lease,f.draw);
  f.pass.render(f.lease,f.draw);
  expect(f.eager).toEqual([true,true,true,true,true]);
});
