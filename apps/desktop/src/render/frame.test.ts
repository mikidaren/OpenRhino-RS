import { expect, it } from "vitest";
import { OrthographicCamera, PerspectiveCamera, Vector3 } from "three";
import { aspectOf, cropped, formats, frame } from "./frame";

it("maps the frame corners to exported NDC for portrait and landscape, including shifted lenses", () => {
  for (const view of [0.7, 1.9]) {
    for (const format of formats) {
      const ratio = aspectOf(format);
      const { x, y } = frame(view, ratio);
      expect((x * view) / y).toBeCloseTo(ratio);
      expect(Math.max(x, y)).toBe(1);
      for (const camera of [new PerspectiveCamera(40, view), new OrthographicCamera(-view, view, 1, -1)]) {
        camera.projectionMatrix.elements[9] = 0.18;
        camera.projectionMatrixInverse.copy(camera.projectionMatrix).invert();
        const before = camera.projectionMatrix.clone();
        const output = cropped(camera, view, ratio);
        const edge = new Vector3(-x, y, 0.5).unproject(camera).project(output);
        expect(edge.x).toBeCloseTo(-1);
        expect(edge.y).toBeCloseTo(1);
        expect(camera.projectionMatrix).toEqual(before);
        expect(cropped(camera, view, 0)).toBe(camera);
      }
    }
  }
});
