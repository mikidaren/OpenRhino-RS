import { describe, expect, it } from "vitest";
import { BoxGeometry, InstancedMesh, Matrix4, MeshBasicMaterial, OrthographicCamera, Vector2 } from "three";
import { Workspace } from "./workspace";
import { marqueeAssets } from "./marquee";
import { defaultMount } from "./model";
import type { Instance } from "./archive";

function chair(key: string, x: number): Instance {
  return {
    key,
    family: key,
    id: key,
    point: [x, 0, 0],
    angle: 0,
    plane: [0, 0, 0, 1],
    layer: "A",
    scale: 1,
    mount: defaultMount(),
  };
}
function pair() {
  const w = new Workspace();
  w.instances = [chair("a", -2), chair("b", 2), chair("c", 6)];
  w.select("a");
  w.select("b", true);
  return w;
}

describe("asset sets", () => {
  it("toggles membership and moves relative to the last base point in a single history step", () => {
    const w = pair();
    w.select("a", true);
    expect([...w.selection]).toEqual(["b"]);
    w.select("a", true);
    const before = w.instances;
    w.transform({ point: [1, 2, 3] }, false);
    expect(w.instances.map((i) => i.point)).toEqual([
      [1, 2, 3],
      [5, 2, 3],
      [6, 0, 0],
    ]);
    expect(w.undoLatest(false)).toBe(true);
    expect(w.instances).toBe(before);
    expect(w.undoLatest(true)).toBe(true);
    expect(w.instances[1].point).toEqual([5, 2, 3]);
  });
  it("keeps the center fixed on rotation, copies once, and deletes only the copies", () => {
    const w = pair();
    w.rotate(90);
    expect(w.instances[0].point[1]).toBeCloseTo(-2);
    expect(w.instances[1].point[1]).toBeCloseTo(2);
    w.transform({ point: [5, 5, 0] }, true);
    expect(w.instances[3].point[1]).toBeCloseTo(1);
    expect(w.selection.size).toBe(2);
    w.command("delete");
    expect(w.instances.map((i) => i.key)).toEqual(["a", "b", "c"]);
    expect(w.past).toHaveLength(3);
  });
  it("checks overrides across every selected family before changing style and layer", () => {
    const w = pair();
    const other = w.instances[2];
    w.instances[0].zones = { 1: "oak" };
    w.edit({ layer: "B" });
    w.focus = "seat";
    expect(w.losesZones(false)).toBe(true);
    w.swap(false);
    expect(w.instances.map((i) => [i.id, i.layer])).toEqual([
      ["seat", "B"],
      ["seat", "B"],
      ["c", "A"],
    ]);
    expect(w.instances[2]).toBe(other);
    w.history(false);
    expect(w.instances[0].zones).toEqual({ 1: "oak" });
  });
  it("distinguishes contained and crossing occurrences even in a multipart draw", () => {
    const camera = new OrthographicCamera(-5, 5, 5, -5, 0.1, 20);
    camera.position.z = 10;
    camera.updateMatrixWorld();
    const mesh = new InstancedMesh(new BoxGeometry(), new MeshBasicMaterial(), 4);
    [-2, 2, -1, 3].forEach((x, j) => mesh.setMatrixAt(j, new Matrix4().makeTranslation(x, 0, 0)));
    const [a, b] = pair().instances;
    const draw = new Map([[mesh, [a, b, a, b]]]);
    const left = new Vector2(-0.6, 0.5),
      right = new Vector2(0.45, -0.5);
    expect(marqueeAssets(draw, camera, left, right)).toEqual(["a"]);
    expect(marqueeAssets(draw, camera, right, left)).toEqual(["a", "b"]);
    mesh.dispose();
    mesh.geometry.dispose();
    mesh.material.dispose();
  });
});
