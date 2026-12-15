import { expect, it } from "vitest";
import { OrthographicCamera, PerspectiveCamera, Raycaster, Vector2, Vector3 } from "three";
import type { Pt } from "../core/geometry/math";
import { findPencilAuthoredOccurrence, inferPencilReference, pointOnPencilReference, type PencilReferenceEdge } from "./sketchPencilReference";

const size = { width: 980, height: 730 };
const anchor: Pt = [1.25, -0.5, 0];
const xy: Pt = [0, 0, 1];
const source = { editableLine: "edge-1" };
const edge: PencilReferenceEdge = { source, a: [-3,-2,0], b: [-1,0,0] };
const scope = { session: {}, view: {}, revision: 7 };
const near = (actual: Pt | undefined, expected: Pt) => {
  expect(actual).toBeDefined();
  actual!.forEach((n, i) => expect(n).toBeCloseTo(expected[i]!, 9));
};
function camera(p: Pt, lookAt = anchor, ortho = false) {
  const c = ortho ? new OrthographicCamera(-8, 8, 8, -8, .01, 100) :
    new PerspectiveCamera(55, size.width/size.height, .01, 100);
  c.position.set(...p); c.lookAt(...lookAt); c.updateProjectionMatrix(); c.updateMatrixWorld();
  return c;
}
function pointer(c: ReturnType<typeof camera>, point: Pt, px = 0, py = 0) {
  const n = new Vector3(...point).project(c);
  const cursor = new Vector2(n.x+2*px/size.width, n.y-2*py/size.height);
  const ray = new Raycaster(); ray.setFromCamera(cursor,c);
  return {cursor, ray:ray.ray, camera:c, size};
}

it("locks a genuine diagonal parallel in perspective and resolves later distances along the same world line", () => {
  const c = camera([10,-12,8]);
  const start = pointer(c, [3.25,1.5,0],2);
  const lock = inferPencilReference(anchor, xy, [edge], scope, start);
  expect(lock?.kind).toBe("parallel");
  const later = pointer(c, [5.25,3.5,0]);
  near(pointOnPencilReference(lock!,edge,scope,later)?.point,[5.25,3.5,0]);
  near(pointOnPencilReference(lock!,edge,scope,later,1)?.point,
    [1.25+6/Math.sqrt(2),-.5+6/Math.sqrt(2),0]);
});

it("uses the actual drawing plane for perpendicular, not screen right-angle or world XY", () => {
  const base: Pt = [1.25,2,-.5];
  const vertical: PencilReferenceEdge = {source, a:[-3,2,-2], b:[-1,2,0]};
  const c = camera([10,-12,8],base);
  const hit = pointer(c,[4.25,2,-3.5]);
  const lock = inferPencilReference(base,[0,1,0],[vertical],scope,hit);
  expect(lock?.kind).toBe("perpendicular");
  near(pointOnPencilReference(lock!,vertical,scope,hit)?.point,[4.25,2,-3.5]);
});

it("rejects no unique eligible source, an off-plane or degenerate reference, no relation, and ambiguous projections", () => {
  const c = camera([10,-12,8]);
  const hit = pointer(c,[3.25,1.5,0]);
  for (const edges of [[],[edge, {...edge,source:{}}],[{...edge,b:edge.a}],[{...edge,b:[-1,0,1] as Pt}]]) {
    expect(inferPencilReference(anchor,xy,edges,scope,hit)).toBeNull();
  }
  expect(inferPencilReference(anchor,xy,[edge],scope,pointer(c,[5.25,-.5,0]))).toBeNull();
  // In this edge-on plane both plausible directions flatten to the same screen line.
  const edgeOn = camera([11.25,-.5,0],anchor,true);
  expect(inferPencilReference(anchor,xy,[edge],scope,pointer(edgeOn,[3.25,1.5,0]))).toBeNull();
});

it("cannot reuse a missing/edited source or a reference acquired in another view, document revision, or stroke", () => {
  const c = camera([10,-12,8]);
  const hit = pointer(c,[3.25,1.5,0]);
  const lock = inferPencilReference(anchor,xy,[edge],scope,hit)!;
  for (const stale of [null, {...edge,source:{}}, {...edge,b:[-1,0.1,0] as Pt}]) {
    expect(pointOnPencilReference(lock,stale,scope,hit)).toBeNull();
  }
  for (const stale of [{...scope, session:{}}, {...scope, view:{}}, {...scope,revision:8}]) {
    expect(pointOnPencilReference(lock,edge,stale,hit)).toBeNull();
  }
  expect(pointOnPencilReference(lock,edge,scope,hit,100)).toBeNull(); // rounds to anchor
  const endOn = camera([5.25,3.5,0]);
  expect(pointOnPencilReference(lock,edge,scope,pointer(endOn,anchor,5))).toBeNull();
});


it("certifies the rendered authored curve index, never a generated or duplicate ID", () => {
  const standalone = {id:"line"};
  const generated = {id:"preview"};
  expect(findPencilAuthoredOccurrence([generated],[standalone],"line",1)).toBe(standalone);
  expect(findPencilAuthoredOccurrence([generated],[standalone],"line",0)).toBeNull();
  expect(findPencilAuthoredOccurrence([standalone],[standalone],"line",1)).toBeNull();
  expect(findPencilAuthoredOccurrence([],[standalone,{id:"line"}],"line")).toBeNull();
  expect(findPencilAuthoredOccurrence([{}],[{id:"curve_0"}],"curve_0",1)).toBeNull();
});
