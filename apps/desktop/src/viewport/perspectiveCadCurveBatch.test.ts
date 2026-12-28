import * as THREE from "three";
import { describe, expect, it, vi } from "vitest";
import { buildSceneCurve } from "./materials";
import { perspectiveCadBatch } from "./perspectiveCadCurveBatch";

function setup(count = 512, survey?: (i: number) => number) {
  const scene = new THREE.Scene(), model = new THREE.Group();
  const solid = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshBasicMaterial());
  const note = new THREE.Sprite(new THREE.SpriteMaterial());
  note.renderOrder = 999;
  scene.add(model, note);
  model.add(solid);
  const records = Array.from({length: count}, (_, i) => buildSceneCurve({
    model, curveIndex: i, isSelectedCurve: false, isLockedCurve: false, standalone: true,
    curve: {id: "l" + i, kind: "Line", closed: false, points: [
      {x: survey ? survey(i) + i * 0.0004 : i%100, y: survey ? 0 : Math.floor(i/100), z: 0},
      {x: survey ? survey(i) + i * 0.0004 + 0.003 : i%100 + 0.75, y: survey ? 1 : Math.floor(i/100), z: 0},
    ]},
  })!);
  const batch = perspectiveCadBatch(model), camera = new THREE.PerspectiveCamera(55, 1, 0.01, 1000);
  camera.position.set(50, -100, 50);
  camera.lookAt(50, 0, 0);
  batch.replace(records);
  return {scene, model, records, solid, note, batch, camera};
}

const drawLines = (model: THREE.Group) => model.children.filter((o): o is THREE.LineSegments => o instanceof THREE.LineSegments);
const sourceLine = (record: ReturnType<typeof setup>["records"][number]) => record.object as THREE.Line<THREE.BufferGeometry, THREE.LineBasicMaterial>;

describe("Perspective CAD draw batching", () => {
  it("submits one line draw for 5,000 curves with no original model traversal, keeps solids, text and original ray IDs", () => {
    const {scene, model, records, solid, note, batch, camera} = setup(5000);
    const original = model.children;
    const ray = new THREE.Raycaster(new THREE.Vector3(19.5, 21, 2), new THREE.Vector3(0, 0, -1));
    ray.params.Line!.threshold = 0.005;
    model.updateMatrixWorld();
    const hit = ray.intersectObjects(original)[0]?.object;
    expect(hit?.userData.curveId).toBe("l2119");
    const matrix = vi.spyOn(hit, "updateMatrixWorld");
    let submitted: THREE.LineSegments | undefined;
    const draw = () => {
      scene.updateMatrixWorld(true);
      expect(model.children).toHaveLength(2);
      expect(model.children[0]).toBe(solid);
      expect(note.parent).toBe(scene);
      expect(matrix).not.toHaveBeenCalled();
      const line = drawLines(model)[0];
      expect(line.geometry.index?.count).toBe(10_000);
      expect(line.geometry.getAttribute("position").count).toBe(10_000);
      if (submitted) expect(line).toBe(submitted);
      submitted = line;
    };
    expect(batch.render(camera, draw)).toBe(true);
    expect(batch.render(camera, draw)).toBe(true);
    expect(model.children).toBe(original);
    expect(hit.parent).toBe(model);
    expect(ray.intersectObjects(records.map(r => r.object))[0].object).toBe(hit);
  });

  it("keeps Three's far-to-near ordering and color/opacity, with selection in a separate render order", () => {
    const {model, records, batch, camera} = setup();
    const selected = records.slice(0, 7);
    selected.forEach(record => record.setSelected(true));
    batch.selectionChanged(selected.map(r => r.id));
    let lastIndices: THREE.BufferAttribute | undefined;
    let positions: THREE.BufferAttribute | THREE.InterleavedBufferAttribute | undefined;
    const draw = () => {
      const [ordinary, highlight] = drawLines(model);
      expect(ordinary.renderOrder).toBe(1);
      expect(highlight.renderOrder).toBe(6);
      expect(highlight.geometry.index!.count).toBe(selected.length * 2);
      const compare = (a: THREE.Line, b: THREE.Line) => {
        const matrix = new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse);
        // Three sorts clip-space z, before homogeneous divide.
        const z = (o: THREE.Line) => {
          const p = o.geometry.boundingSphere!.center;
          return new THREE.Vector4(p.x, p.y, p.z, 1).applyMatrix4(matrix).z;
        };
        return z(b) - z(a) || a.id - b.id;
      };
      const expected = records.slice(selected.length).map(sourceLine).sort(compare);
      const xyz = ordinary.geometry.getAttribute("position");
      const colors = ordinary.geometry.getAttribute("color");
      const index = ordinary.geometry.index!;
      for (let i = 0; i < expected.length; i++) {
        const src = expected[i];
        const n = index.getX(i * 2);
        expect([xyz.getX(n), xyz.getY(n)]).toEqual([
          src.geometry.attributes.position.getX(0), src.geometry.attributes.position.getY(0),
        ]);
        expect(colors.getX(n)).toBeCloseTo(src.material.color.r);
        expect(colors.getW(n)).toBeCloseTo(src.material.opacity);
      }
      if (lastIndices) expect(index).toBe(lastIndices);
      if (positions) expect(xyz).toBe(positions);
      lastIndices = index;
      positions = xyz;
    };
    expect(batch.render(camera, draw)).toBe(true);
    camera.position.set(50, 100, 25);
    camera.lookAt(50, 0, 0);
    expect(batch.render(camera, draw)).toBe(true);
  });

  it("preserves a common survey translation and keeps distinct survey anchors on the ordinary path", () => {
    const {model, records, batch, camera} = setup(512, () => 50_000.1701);
    expect(records.every(r => r.object.position.x === 50_000)).toBe(true);
    expect(batch.render(camera, () => {
      const [packed] = drawLines(model);
      const source = sourceLine(records[5]);
      expect(packed.position.x).toBe(source.position.x);
      expect(packed.geometry.getAttribute("position").getX(10)).toBe(source.geometry.attributes.position.getX(0));
    })).toBe(true);

    const mixed = setup(512, i => 50_000.1701 + (i % 2) * 10);
    const ordinary = vi.fn(() => expect(mixed.model.children).toHaveLength(513));
    expect(mixed.batch.render(mixed.camera, () => { throw new Error("unexpected batch"); }, ordinary)).toBe(false);
    expect(ordinary).toHaveBeenCalledTimes(1);
  });

  it("refreshes sort centers after a model root transform while preserving the ordinary fallback", () => {
    const {model, batch, camera} = setup();
    expect(batch.render(camera, () => expect(drawLines(model)).toHaveLength(1))).toBe(true);
    model.position.x = 2;
    expect(batch.render(camera, () => { throw new Error("stale sort centers"); },
      () => expect(model.children).toHaveLength(513))).toBe(false);
    expect(batch.render(camera, () => expect(drawLines(model)).toHaveLength(1))).toBe(true);
  });

  it("restores original children after a render throws and revokes on the next geometry generation", () => {
    const {model, batch, camera} = setup();
    const original = model.children;
    expect(() => batch.render(camera, () => { throw Error("render interrupted"); })).toThrow("render interrupted");
    expect(model.children).toBe(original);
    batch.revoke();
    expect(batch.render(camera, () => expect(model.children).toBe(original))).toBe(false);
  });
});
