import * as THREE from "three";
import type { CurveRecord } from "./materials";

const MIN_CURVES = 512;
type Position = THREE.BufferAttribute;
type Row = {
  object: THREE.Line<THREE.BufferGeometry, THREE.LineBasicMaterial>;
  positions: Position;
  segments: number;
};

function makeDraw(rows: readonly Row[], anchor: THREE.Vector3, renderOrder: number) {
  const count = rows.reduce((n, row) => n + row.segments * 2, 0);
  const xyz = new Float32Array(count * 3);
  const rgba = new Float32Array(count * 4);
  const index = new THREE.BufferAttribute(new Uint32Array(count), 1).setUsage(THREE.DynamicDrawUsage);
  const centers = new Float64Array(rows.length * 3);
  const depths = new Float64Array(rows.length);
  const offsets = new Uint32Array(rows.length + 1);
  const ids = new Float64Array(rows.length);
  const order = new Uint32Array(rows.length);
  const center = new THREE.Vector3();
  let n = 0;
  rows.forEach(({object, positions, segments}, row) => {
    offsets[row] = n;
    order[row] = row;
    ids[row] = object.id;
    if (!object.geometry.boundingSphere) object.geometry.computeBoundingSphere();
    center.copy(object.geometry.boundingSphere!.center).applyMatrix4(object.matrixWorld).toArray(centers, row * 3);
    const {r, g, b} = object.material.color;
    const opacity = object.material.opacity;
    const endpoint = (i: number) => {
      xyz[n * 3] = positions.getX(i);
      xyz[n * 3 + 1] = positions.getY(i);
      xyz[n * 3 + 2] = positions.getZ(i);
      rgba[n * 4] = r; rgba[n * 4 + 1] = g; rgba[n * 4 + 2] = b; rgba[n * 4 + 3] = opacity;
      n++;
    };
    for (let i = 0; i < segments; ++i) { endpoint(i); endpoint((i + 1) % positions.count); }
  });
  offsets[rows.length] = n;

  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(xyz, 3));
  geometry.setAttribute("color", new THREE.BufferAttribute(rgba, 4));
  geometry.setIndex(index);
  const material = new THREE.LineBasicMaterial({vertexColors: true, transparent: true});
  const object = new THREE.LineSegments(geometry, material);
  object.name = "perspectiveCadCurveBatch";
  object.position.copy(anchor);
  object.renderOrder = renderOrder;
  let ax = NaN, ay = NaN, az = NaN, at = NaN;
  const compare = (a: number, b: number) => depths[b] - depths[a] || ids[a] - ids[b];
  return {
    object,
    sort(m: ArrayLike<number>) {
      if (ax === m[2] && ay === m[6] && az === m[10] && at === m[14]) return;
      ax = m[2]; ay = m[6]; az = m[10]; at = m[14];
      // Match Three WebGL's transparent order (clip-space z, then creation ID).
      // Sorting reusable compact arrays preserves blend/depth ordering at
      // crossings without revisiting scene objects or rewriting vertex buffers.
      for (let i = 0; i < order.length; ++i) {
        depths[i] = ax * centers[i * 3] + ay * centers[i * 3 + 1] + az * centers[i * 3 + 2] + at;
      }
      order.sort(compare);
      let out = 0;
      for (let i = 0; i < order.length; ++i) {
        const row = order[i];
        for (let j = offsets[row]; j < offsets[row + 1]; ++j) index.array[out++] = j;
      }
      index.needsUpdate = true;
    },
    dispose() { geometry.dispose(); material.dispose(); },
  };
}

function build(model: THREE.Group, records: readonly CurveRecord[]) {
  model.updateWorldMatrix(true, false);
  const original = model.children;
  const batchable = new Set<THREE.Object3D>();
  const ordinary: Row[] = [], selected: Row[] = [];
  const anchor = records[0].object.position;
  for (const {object} of records) {
    // These are the standard CurveRecords produced by buildSceneCurve.
    // Mixed per-object anchors must not be rounded into a shared vertex frame.
    if (!(object instanceof THREE.Line) || object instanceof THREE.LineSegments ||
        !object.visible || object.parent !== model || object.children.length ||
        !object.position.equals(anchor) || object.quaternion.x || object.quaternion.y ||
        object.quaternion.z || object.quaternion.w !== 1 ||
        object.scale.x !== 1 || object.scale.y !== 1 || object.scale.z !== 1 ||
        !object.matrixAutoUpdate || object.layers.mask !== 1 ||
        !(object.material instanceof THREE.LineBasicMaterial) ||
        !object.material.transparent || !object.material.visible ||
        object.material.vertexColors || object.material.clippingPlanes?.length ||
        (object.renderOrder !== 1 && object.renderOrder !== 6)) return;
    const geometry = object.geometry, positions = geometry.getAttribute("position");
    if (!(positions instanceof THREE.BufferAttribute) || !(positions.array instanceof Float32Array) || positions.itemSize !== 3 ||
        geometry.index || geometry.drawRange.start || geometry.drawRange.count !== Infinity) return;
    object.updateWorldMatrix(false, false);
    const segments = object instanceof THREE.LineLoop ? positions.count : positions.count - 1;
    (object.renderOrder === 6 ? selected : ordinary).push({object, positions, segments});
    batchable.add(object);
  }
  const draws = [
    ...(ordinary.length ? [makeDraw(ordinary, anchor, 1)] : []),
    ...(selected.length ? [makeDraw(selected, anchor, 6)] : []),
  ];
  for (const {object} of draws) object.parent = model;
  return {
    original, count: original.length, world: model.matrixWorld.clone(),
    children: [...original.filter(object => !batchable.has(object)), ...draws.map(({object}) => object)],
    draws,
  };
}

class PerspectiveCadCurveBatch {
  private records?: readonly CurveRecord[];
  private selection?: readonly string[];
  private draws?: NonNullable<ReturnType<typeof build>>;
  private attempted = false;
  private readonly projection = new THREE.Matrix4();

  constructor(private readonly model: THREE.Group) {}

  replace(records: readonly CurveRecord[]) {
    this.revoke();
    if (records.length >= MIN_CURVES) this.records = records;
  }

  selectionChanged(ids: readonly string[]) {
    if (this.selection === ids || (!this.selection?.length && !ids.length)) return;
    this.selection = ids;
    this.clearDraws();
  }

  private clearDraws() {
    this.draws?.draws.forEach(draw => draw.dispose());
    this.draws = undefined;
    this.attempted = false;
  }

  revoke() {
    this.clearDraws();
    this.records = undefined;
  }

  render(camera: THREE.PerspectiveCamera, draw: () => void, fallback = draw) {
    const model = this.model;
    if (this.records && !this.attempted && model.visible) {
      this.attempted = true;
      this.draws = build(model, this.records);
    }
    const batch = this.draws;
    if (!batch || !model.visible || model.children !== batch.original ||
        model.children.length !== batch.count || camera.layers.mask !== 1) {
      fallback();
      return false;
    }
    model.updateWorldMatrix(true, false);
    if (!model.matrixWorld.equals(batch.world)) {
      this.clearDraws();
      fallback();
      return false;
    }
    camera.updateWorldMatrix(true, false);
    const depthRow = this.projection.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse).elements;
    for (const draw of batch.draws) draw.sort(depthRow);
    // Only the synchronous renderer sees proxy children. The scene model,
    // stored geometry and all picker/snap/Undo references remain authoritative.
    model.children = batch.children;
    try { draw(); }
    finally { model.children = batch.original; }
    return true;
  }
}

const batches = new WeakMap<THREE.Group, PerspectiveCadCurveBatch>();
export function perspectiveCadBatch(model: THREE.Group) {
  let batch = batches.get(model);
  if (!batch) {
    batch = new PerspectiveCadCurveBatch(model);
    batches.set(model, batch);
  }
  return batch;
}
