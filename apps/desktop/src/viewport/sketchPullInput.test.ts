import { Ray, Vector3 } from "three";
import { expect, it } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import { extractCoplanarFaceRegion } from "../rhino/arch";
import { pullProjection, sameSketchPullView } from "./sketchPullInput";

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


it("keeps a sketch pull alive for idle pose roundoff but not real navigation", () => {
  const frame = (camera = "camera-1", x = 61, q = 0.32, width = 860, zoom = 1) =>
    [camera, 52,146,width,579, x,-61,48, 0.5,0.2,q,0.77, zoom,...Array(15).fill(0)].join(",");
  const original = frame();
  expect(sameSketchPullView(original, frame("camera-1",61 + 6e-13,0.32 + 5e-15))).toBe(true);
  expect(sameSketchPullView(original, frame("camera-1",61 + 1e-4))).toBe(false);
  expect(sameSketchPullView(original, frame("camera-1",61,0.32 + 1e-6))).toBe(false);
  expect(sameSketchPullView(original, frame("camera-2"))).toBe(false);
  expect(sameSketchPullView(original, frame("camera-1",61,0.32,861))).toBe(false);
  expect(sameSketchPullView(original, frame("camera-1",61,0.32,860,1.001))).toBe(false);
});

it("allows a verified end-on hit to take typed P distances without ever inferring mouse depth",()=>{
  const down=new Ray(new Vector3(2,-1,10),new Vector3(0,0,-1));
  const typed=pullProjection(face,down,true);
  expect(typed).toBeDefined();
  expect(typed!(new Ray(down.origin,new Vector3(1,1,-1).normalize()))).toBeNull();
  expect(pullProjection(face,new Ray(down.origin,new Vector3(0,0,1)),true)).toBeUndefined();
  expect(pullProjection({...face,normal:[0,0,0]},down,true)).toBeUndefined();
});
