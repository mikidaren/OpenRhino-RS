import { Box3, Line, Vector3, type Object3D, type Raycaster } from "three";

const MIN_CURVES = 512;
const LEAF_SIZE = 12;
type Row = { order: number; box: Box3 };
type Node = { box: Box3; start: number; end: number } | { box: Box3; left: Node; right: Node };
type Snapshot = { tree?: { root: Node | null; rows: Row[]; fallback: number[] } };

const snapshots = new WeakMap<readonly Object3D[], Snapshot>();
const owners = new WeakMap<Object3D, Snapshot>();

/** Only renderer-owned generations are indexed. Source objects stay in the
 * scene for Three's exact raycast, identity, visibility and equal-hit order. */
type LiveCurves = { readonly current: readonly Object3D[] };

export function registerCurvePickIndex(curves: readonly Object3D[], live?: LiveCurves) {
  if (!Array.isArray(curves) || curves.length < MIN_CURVES) return;
  const owner: Snapshot = {};
  snapshots.set(curves, owner);
  if (live && typeof requestIdleCallback === "function") prewarm(live, owner);
}

function prewarm(live: LiveCurves, owner: Snapshot) {
  // Do not capture the old scene array. A rebuild or unmount publishes a
  // different array, and an immediate click may have already built this index.
  requestIdleCallback(() => {
    const curves = live && Array.isArray(live.current) ? live.current : null;
    if (curves && snapshots.get(curves) === owner && !owner.tree) owner.tree = build(curves, owner);
  });
}

/** Gumball moves display residents before publishing a new document generation. */
export function invalidateCurvePickBounds(object: Object3D | null | undefined) {
  if (!object) return;
  const owner = owners.get(object);
  if (owner) owner.tree = undefined;
}

function worldBounds(object: Object3D): Box3 | undefined {
  // Three's local threshold depends on Line.scale. Use the unchanged ordinary
  // picker for other raycast implementations and transformed display proxies.
  if (!object || !(object instanceof Line) || object.raycast !== Line.prototype.raycast ||
      !object.scale || object.scale.x !== 1 || object.scale.y !== 1 || object.scale.z !== 1) return;
  object.updateWorldMatrix(true, false);
  const m = object.matrixWorld && object.matrixWorld.elements;
  if (!m || m.length < 16) return;
  if (m[0] !== 1 || m[5] !== 1 || m[10] !== 1 || m[15] !== 1 ||
      m[1] || m[2] || m[3] || m[4] || m[6] || m[7] || m[8] || m[9] || m[11]) return;
  if (!Number.isFinite(m[12] + m[13] + m[14])) return;
  const geometry = object.geometry;
  if (!geometry) return;
  const position = geometry.getAttribute ? geometry.getAttribute("position") : null;
  if (!position || !position.count) return;
  if (!geometry.boundingBox) geometry.computeBoundingBox();
  const bb = geometry.boundingBox;
  if (!bb) return;
  const box = bb.clone().translate(new Vector3(m[12], m[13], m[14]));
  const { min, max } = box;
  if (!box.isEmpty() && Number.isFinite(min.x + min.y + min.z + max.x + max.y + max.z)) return box;
}

function buildNode(rows: Row[], start = 0, end = rows.length): Node {
  const box = new Box3();
  for (let i = start; i < end; i++) box.union(rows[i].box);
  if (end - start <= LEAF_SIZE) return { box, start, end };
  const { min, max } = box;
  const dx = max.x - min.x, dy = max.y - min.y, dz = max.z - min.z;
  const axis = dx >= dy && dx >= dz ? "x" : dy >= dz ? "y" : "z";
  const mid = (min[axis] + max[axis]) / 2;
  let split = start;
  for (let i = start; i < end; i++) {
    const { min, max } = rows[i].box;
    if ((min[axis] + max[axis]) / 2 < mid) {
      const row = rows[i];
      rows[i] = rows[split];
      rows[split++] = row;
    }
  }
  // Coincident centroids/large outliers must not make a deep tree.
  const minSide = (end - start) / 8;
  if (split - start < minSide || end - split < minSide) split = (start + end) >> 1;
  return { box, left: buildNode(rows, start, split), right: buildNode(rows, split, end) };
}

function build(curves: readonly Object3D[], owner: Snapshot): NonNullable<Snapshot["tree"]> {
  const rows: Row[] = [], fallback: number[] = [];
  if (!Array.isArray(curves)) return { root: null, rows, fallback };
  curves.forEach((object, order) => {
    if (!object) { fallback.push(order); return; }
    owners.set(object, owner);
    const box = worldBounds(object);
    if (box) rows.push({ order, box });
    else fallback.push(order);
  });
  return { root: rows.length ? buildNode(rows) : null, rows, fallback };
}

export function indexedCurveCandidates<T extends Object3D>(curves: readonly T[], ray: Raycaster, radiusForBounds?: (box: Box3) => number): readonly T[] {
  if (!Array.isArray(curves)) return curves ?? [];
  if (!ray || !ray.ray || !ray.ray.origin || !Number.isFinite(ray.ray.origin.x + ray.ray.origin.y + ray.ray.origin.z)) return curves;
  const owner = snapshots.get(curves), radius = ray.params && ray.params.Line ? ray.params.Line.threshold : undefined;
  if (!owner || (!radiusForBounds && (radius === undefined || !Number.isFinite(radius) || radius < 0))) return curves;
  const { root, rows, fallback } = owner.tree ??= build(curves, owner);
  if (!root) return curves;
  const orders = [...fallback], expanded = new Box3();
  const intersects = (box: Box3) => {
    if (!box || !box.min || !box.max) return true;
    const roundoff = 16 * Number.EPSILON * Math.max(
      1, Math.abs(box.min.x), Math.abs(box.min.y), Math.abs(box.min.z),
      Math.abs(box.max.x), Math.abs(box.max.y), Math.abs(box.max.z),
      Math.abs(ray.ray.origin.x), Math.abs(ray.ray.origin.y), Math.abs(ray.ray.origin.z),
    );
    let inflation: number;
    try { inflation = radiusForBounds ? radiusForBounds(box) : (radius as number); } catch { return true; }
    if (!Number.isFinite(inflation) || inflation < 0) return true;
    return ray.ray.intersectsBox(expanded.copy(box).expandByScalar(inflation + roundoff));
  };
  const visit = (node: Node) => {
    if (!intersects(node.box)) return;
    if ("start" in node) {
      for (let i = node.start; i < node.end; i++) if (intersects(rows[i].box)) orders.push(rows[i].order);
    } else {
      visit(node.left);
      visit(node.right);
    }
  };
  visit(root);
  const seen = new Set<number>();
  const unique = orders.filter(o => { if (seen.has(o)) return false; seen.add(o); return true; });
  return unique.sort((a, b) => a - b).map(order => curves[order]).filter(Boolean) as readonly T[];
}
