import { expect, it } from "vitest";
import { BufferGeometry, Line, OrthographicCamera, Raycaster, Vector2, Vector3 } from "three";
import { orthoCurvePickRadius } from "../viewport/curvePickRadius";

it("picks the far profile under the cursor rather than an unrelated nearer edge", () => {
  const camera = new OrthographicCamera(-25, 25, 7.8, -7.8, 0.1, 5000);
  camera.position.z = 250;
  camera.updateMatrixWorld();
  const edge = (x: number, z: number) => new Line(new BufferGeometry()
    .setFromPoints([new Vector3(x, -5, z), new Vector3(x, 5, z)]));
  const outer = edge(-5, 0), inner = edge(-3, 3), coincident = edge(-5, 4);
  const ray = new Raycaster();
  ray.setFromCamera(new Vector2(-5 / 25, 0), camera);
  ray.params.Line.threshold = orthoCurvePickRadius(camera, 326);
  expect(ray.intersectObjects([inner, outer])[0]?.object).toBe(outer);
  expect(ray.intersectObjects([inner, outer, coincident])[0]?.object).toBe(coincident);
});

it("retains five pixels after zoom or a smaller pane", () => {
  const c = { top:10, bottom:-10, zoom:1 };
  expect(orthoCurvePickRadius(c, 400)).toBeCloseTo(0.25);
  expect(orthoCurvePickRadius({ ...c, zoom:2 }, 400)).toBeCloseTo(0.125);
  expect(orthoCurvePickRadius(c, 200)).toBeCloseTo(0.5);
});
