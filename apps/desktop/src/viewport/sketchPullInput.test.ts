import { Ray, Vector3 } from "three";
import { expect, it } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import { extractCoplanarFaceRegion } from "../rhino/arch";
import { pullProjection } from "./sketchPullInput";

const mesh = makeBox(8,7,6,{x:0,y:0,z:0});
const face = Array.from({length:12},(_,i)=>extractCoplanarFaceRegion(mesh,i)!).find(f=>f.normal[2]===1)!;

it("measures signed distance through the picked point instead of the centroid", () => {
  const eye = new Vector3(9,-8,13), hit = new Vector3(2,-1,3);
  const ray = (distance: number) => new Ray(eye, hit.clone().add(new Vector3(0,0,distance)).sub(eye).normalize());
  const project = pullProjection(face, ray(0))!;
  for (const d of [0, -.001, .225, -2.1]) expect(project(ray(d))).toBeCloseTo(d,10);
  expect(project(new Ray(eye, new Vector3(0,0,-1)))).toBeNull();
  expect(project(new Ray(eye, ray(1).direction.negate()))).toBeNull();
});

it("does not invent a drag depth for an end-on face", () => {
  expect(pullProjection(face, new Ray(new Vector3(2,-1,10), new Vector3(0,0,-1)))).toBeUndefined();
});
