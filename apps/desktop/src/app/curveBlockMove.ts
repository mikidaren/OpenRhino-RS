import type { Tomo3DBlockDef, Tomo3DBlockInstance } from "../core/projectIO";
import { affinePointTransform } from "../core/geometry/meshPlacement";
import type { CurveData, TriMeshData } from "../types/blueprint";

type Point = [number, number, number];
type Scene = {
  blocks: Tomo3DBlockDef[];
  blockInstances: Tomo3DBlockInstance[];
  curves: CurveData[];
  meshes: TriMeshData[];
};

const fail = (error: string) => ({ ok: false as const, error });
const finite = (p: Point) => p.length === 3 && p.every(Number.isFinite);
const point = (p: CurveData["points"][number]): Point => [p.x, p.y, p.z];
const coordinateAgrees = (a: number, b: number) =>
  Math.abs(a - b) <= 1e-9 + Number.EPSILON * 32 * Math.max(Math.abs(a), Math.abs(b));

/** Stage translation of a whole legacy curve-only block. The caller must
 * commit the translated member curves and placement array together. */
export function stageCurveBlockMoves(
  scene: Scene, targets: readonly string[], delta: Point, unavailable: ReadonlySet<string>,
) {
  const selected = new Set(targets);
  const idsOfCurves = new Set(scene.curves.flatMap((c) => c.id ? [c.id] : []));
  const owners = scene.blockInstances.filter((o) => [...o.objectIds, ...(o.memberIds ?? [])]
    .some((id) => idsOfCurves.has(id) && selected.has(id)));
  const moved = new Map<string, CurveData>();
  if (owners.length === 0) return { ok: true as const, moved, instances: scene.blockInstances };
  if (!finite(delta)) return fail("Curve block move needs a finite translation.");
  const meshIds = new Set(scene.meshes.map((m) => m.id));
  const moves = new Map<Tomo3DBlockInstance, Tomo3DBlockInstance>();
  for (const owner of owners) {
    const objectIds = owner.objectIds;
    const definitions = scene.blocks.filter((b) => b.name === owner.blockName);
    const def = definitions[0];
    if (!def || definitions.length !== 1 || def.meshes.length > 0 ||
        !objectIds.length || objectIds.length !== def.curves.length ||
        !owner.id || scene.blockInstances.filter((b) => b.id === owner.id).length !== 1 ||
        (owner.instanceId !== undefined && owner.instanceId !== owner.id) ||
        new Set(objectIds).size !== objectIds.length ||
        (owner.memberIds && (owner.memberIds.length !== objectIds.length ||
          owner.memberIds.some((member, i) => member !== objectIds[i]))) ||
        objectIds.some((id) => !id || !selected.has(id) || meshIds.has(id) || unavailable.has(id) ||
          scene.blockInstances.some((b) => b !== owner &&
            (b.objectIds.includes(id) || b.memberIds?.includes(id))))) {
      return fail("Select all members of one complete unlocked curve block. Mixed blocks are not supported.");
    }

    const { scale, angleDeg, insertion } = owner;
    const nextInsertion: Point = [insertion[0] + delta[0], insertion[1] + delta[1], insertion[2] + delta[2]];
    if (!finite(insertion) || !finite(nextInsertion) || !finite(def.basePoint) ||
        !Number.isFinite(scale) || scale <= 0 || !Number.isFinite(angleDeg)) {
      return fail("Curve block placement is not finite. Original retained.");
    }
    function placement(insertionPoint: Point) {
      return affinePointTransform({
        pivot: def!.basePoint,
        translate: [insertionPoint[0] - def!.basePoint[0], insertionPoint[1] - def!.basePoint[1],
          insertionPoint[2] - def!.basePoint[2]],
        scale: [scale, scale, scale], rotateDeg: [0, 0, angleDeg],
      });
    }
    const originalPlacement = placement(insertion), newPlacement = placement(nextInsertion);
    for (const [i, id] of objectIds.entries()) {
      const candidates = scene.curves.filter((c) => c.id === id);
      const curve = candidates[0], original = def.curves[i];
      if (!curve || candidates.length !== 1 || !original || curve.bakeSource || original.bakeSource ||
          curve.kind !== original.kind || curve.closed !== original.closed ||
          !original.points.length || original.points.length !== curve.points.length) {
        return fail("Stored world curves do not match their definition. Original retained.");
      }
      const points: CurveData["points"] = [];
      for (const [j, local] of original.points.entries()) {
        const q = point(curve.points[j]!), src = point(local);
        const before = originalPlacement(src), after = newPlacement(src);
        const drift: Point = [q[0] + delta[0], q[1] + delta[1], q[2] + delta[2]];
        if (![q, src, before, after, drift].every(finite) ||
            before.some((v, k) => !coordinateAgrees(v, q[k]!)) ||
            after.some((v, k) => !coordinateAgrees(v, drift[k]!))) {
          return fail("Stored world curves do not match their definition and placement. Original retained.");
        }
        points.push({ x: drift[0], y: drift[1], z: drift[2] });
      }
      moved.set(id, { ...curve, points });
    }
    moves.set(owner, { ...owner, insertion: nextInsertion });
  }
  return { ok: true as const, moved, instances: scene.blockInstances.map((b) => moves.get(b) ?? b) };
}

