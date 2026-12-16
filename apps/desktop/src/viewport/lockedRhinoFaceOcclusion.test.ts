import { describe, expect, it } from "vitest";
import {
  BoxGeometry, Group, Mesh, MeshBasicMaterial, PerspectiveCamera, Plane, Raycaster, Vector2, Vector3,
} from "three";

import { lockedRhinoFaceOccludes } from "./lockedRhinoFaceOcclusion";

function fixture(material = new MeshBasicMaterial(), camera = new PerspectiveCamera(45, 1, .1, 25)) {
  const mesh = new Mesh(new BoxGeometry(2, 2, 2), material);
  mesh.position.z = -5;
  mesh.updateMatrixWorld();
  camera.updateMatrixWorld();
  const ray = new Raycaster();
  ray.setFromCamera(new Vector2(0, 0), camera);
  const hit = ray.intersectObject(mesh, false)[0]!;
  expect(hit).toBeDefined();
  return {camera, mesh, hit};
}

describe("locked Rhino rendered-face occlusion", () => {
  it("blocks only in an opaque mode, even if transparent is set with opacity 1", () => {
    const {camera, hit} = fixture(new MeshBasicMaterial({transparent:true, opacity:1}));
    for (const display of ["shaded","rendered","arctic","technical"]) {
      expect(lockedRhinoFaceOccludes(hit, camera, display)).toBe(true);
    }
    for (const display of ["wireframe","ghosted","xray"]) {
      expect(lockedRhinoFaceOccludes(hit, camera, display)).toBe(false);
    }
  });

  it.each([
    {transparent:true, opacity:.7}, {visible:false}, {colorWrite:false}, {wireframe:true},
  ])("does not pick-block for non-opaque material %o", params => {
    const {camera, hit} = fixture(new MeshBasicMaterial(params));
    expect(lockedRhinoFaceOccludes(hit, camera, "shaded")).toBe(false);
  });

  it("does not block on invisible objects, ancestors, unsupported or excluded layers", () => {
    const {camera, mesh, hit} = fixture();
    mesh.visible = false;
    expect(lockedRhinoFaceOccludes(hit, camera, "shaded")).toBe(false);
    mesh.visible = true;
    const group = new Group();
    group.visible = false;
    group.add(mesh);
    expect(lockedRhinoFaceOccludes(hit, camera, "shaded")).toBe(false);
    group.visible = true;
    mesh.layers.set(1);
    expect(lockedRhinoFaceOccludes(hit, camera, "shaded")).toBe(false);
    mesh.layers.set(0);
    expect(lockedRhinoFaceOccludes({...hit, face:null}, camera, "shaded")).toBe(false);
  });

  it("uses the actual group's material and preserves clip union/intersection", () => {
    const {camera, mesh, hit} = fixture();
    const face = hit.face!;
    const rendered = new MeshBasicMaterial({
      clippingPlanes: [new Plane(new Vector3(0, 0, 1), 3), new Plane(new Vector3(0, 0, -1), 6)],
    });
    const replacement = new Mesh(mesh.geometry, [new MeshBasicMaterial({transparent:true,opacity:.6}), rendered]);
    const at = {...hit,object:replacement,face:{...face,materialIndex:1}};
    expect(lockedRhinoFaceOccludes(at, camera, "shaded")).toBe(false);
    rendered.clipIntersection = true;
    expect(lockedRhinoFaceOccludes(at, camera, "shaded")).toBe(true);
    expect(lockedRhinoFaceOccludes({...at, face:{...face, materialIndex:0}}, camera, "shaded")).toBe(false);
    expect(lockedRhinoFaceOccludes({...at, face:{...face, materialIndex:9}}, camera, "shaded")).toBe(false);
    rendered.clippingPlanes!.pop();
    expect(lockedRhinoFaceOccludes(at, camera, "shaded")).toBe(false);
  });

  it("ignores ray triangle intersections outside the rendered camera frustum", () => {
    const {camera, hit} = fixture();
    expect(lockedRhinoFaceOccludes(hit, camera, "shaded")).toBe(true);
    for (const point of [new Vector3(0,0,-.03),new Vector3(0,0,-30),new Vector3(0,0,1),
      new Vector3(10,0,-4), new Vector3(0,10,-4),new Vector3(NaN,0,-4)]) {
      expect(lockedRhinoFaceOccludes({...hit,point}, camera, "shaded")).toBe(false);
    }
  });
});
