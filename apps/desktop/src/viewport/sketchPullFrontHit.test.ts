import {BoxGeometry,Mesh,MeshBasicMaterial,PerspectiveCamera,Raycaster,Vector2} from "three";
import {expect,it} from "vitest";
import {sketchPullFrontHit} from "./sketchPullFrontHit";

const camera=new PerspectiveCamera(45,1,1,10);
camera.position.z=5;camera.updateMatrixWorld();
const ray=new Raycaster();ray.setFromCamera(new Vector2(),camera);
function box(z:number){
  const mesh=new Mesh(new BoxGeometry(2,2,.25),new MeshBasicMaterial());
  mesh.position.z=z;mesh.updateMatrixWorld();return mesh;
}

it("refuses coincident objects in either raycast ordering, but accepts the two triangles of a single front object",()=>{
  const a=box(0),b=box(0),behind=box(-2);
  expect(ray.intersectObject(a,false).length).toBeGreaterThan(1);
  expect(sketchPullFrontHit(ray.intersectObjects([a,b],false),camera)).toBeUndefined();
  expect(sketchPullFrontHit(ray.intersectObjects([b,a],false),camera)).toBeUndefined();
  expect(sketchPullFrontHit(ray.intersectObjects([behind,a],false),camera)?.object).toBe(a);
});

it("does not edit a raycast hit that lies in front of the near plane or beyond the far plane",()=>{
  const near=box(4.6),far=box(-7),visible=box(0);
  expect(ray.intersectObjects([near,far],false).length).toBeGreaterThan(0);
  expect(sketchPullFrontHit(ray.intersectObjects([near,far],false),camera)).toBeUndefined();
  expect(sketchPullFrontHit(ray.intersectObjects([near,far,visible],false),camera)?.object).toBe(visible);
});
