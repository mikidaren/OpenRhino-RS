import { expect, it } from "vitest";
import { OrthographicCamera, PerspectiveCamera, Raycaster, Vector2, Vector3 } from "three";
import { axisForKey, canLockAxis, validAxisPreview, worldAxisPoint } from "./sketchAxis";

it("reserves just the three unmodified SketchUp arrow keys", () => {
  expect(["ArrowRight", "ArrowLeft", "ArrowUp", "ArrowDown"].map(key => axisForKey({key})))
    .toEqual([0, 1, 2, null]);
  for (const flag of ["repeat", "defaultPrevented", "ctrlKey", "metaKey", "shiftKey", "altKey", "isComposing"])
    expect(axisForKey({key: "ArrowRight", [flag]: true})).toBeNull();
  expect(axisForKey({key: "ArrowRight", keyCode: 229})).toBeNull();
});

it("locks segments of axis-lock commands, never an initial pick, face-plane or another tool", () => {
  const line = {commandName:"Line", pickedPoints:[[1,2,3] as [number,number,number]], options:{}};
  for (const commandName of ["Line", "Polyline", "Move", "Copy", "Scale1D", "Distance", "Rectangle", "Circle", "Arc", "PushPull"])
    expect(canLockAxis({...line, commandName})).toBe(true);
  for (const other of [{...line,commandName:"Box"},{...line,pickedPoints:[]},
    {...line,options:{__selecting:"Yes"}},{...line,facePlane:{}},{...line,componentTransform:{}},{...line,unitCell:{}}])
    expect(canLockAxis(other)).toBe(false);
});

it("preserves the exact world anchor and recovers signed displacements in both camera types", () => {
  const base: [number,number,number] = [13, -7, 6];
  for (const camera of [new PerspectiveCamera(60, 1), new OrthographicCamera(-10,10,10,-10)]) {
    camera.position.set(20,-19,22);
    camera.lookAt(...base);
    camera.updateMatrixWorld();
    for (const axis of [0,1,2] as const) {
      const end = new Vector3(...base);
      end.setComponent(axis,base[axis]-4);
      const screen = end.clone().project(camera);
      const ray = new Raycaster();
      ray.setFromCamera(new Vector2(screen.x,screen.y),camera);
      const point = worldAxisPoint(base,axis,ray.ray);
      expect(point?.[axis]).toBeCloseTo(base[axis]-4,10);
      expect(point?.[(axis+1)%3]).toBe(base[(axis+1)%3]);
      expect(point?.[(axis+2)%3]).toBe(base[(axis+2)%3]);
    }
  }
  expect(base).toEqual([13,-7,6]);
});

it("rejects a view down the axis and a point behind the camera", () => {
  const camera = new OrthographicCamera(-10,10,10,-10);
  camera.position.z = 10;
  camera.updateMatrixWorld();
  const ray = new Raycaster();
  ray.setFromCamera(new Vector2(0.7,0.4),camera);
  expect(worldAxisPoint([0,0,0], 2, ray.ray)).toBeNull();
  expect(worldAxisPoint([0,0,20], 0, ray.ray)).toBeNull();
  expect(worldAxisPoint([0,3,1], 0, ray.ray)).toEqual([7,3,1]);
});

it("never infers an end point at the perspective camera or near-parallel horizon", () => {
  const ray = new Raycaster().ray;
  ray.origin.set(0,0,10);
  ray.direction.set(0.1,0,-Math.sqrt(0.99));
  expect(worldAxisPoint([0,0,0],2,ray)).toBeNull();
  ray.direction.set(0.00001,0,-1).normalize();
  expect(worldAxisPoint([1,0,0],2,ray)).toBeNull();
});

it("only uses a nonzero current axis preview for scalar distance", () => {
  expect(validAxisPreview([1,2,3], [1,2,3], 2)).toBe(false);
  expect(validAxisPreview([1,2,3], [4,2,3], 2)).toBe(false);
  expect(validAxisPreview([1,2,3], [1,2,-3], 2)).toBe(true);
});
