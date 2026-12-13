import type { SubDCage } from "../core/geometry/subd";

/** Conservative topology gate for a mesh estimate, not a self-intersection or solid test. */
export function hasClosedSubDCage(cage: SubDCage): boolean {
  return hasClosedTopology(cage);
}

export function hasClosedTopology({ vertices, faces }: Pick<SubDCage,"vertices"|"faces">): boolean {
  if (vertices.length < 4 || faces.length < 4) return false;
  // At v, map each incoming neighbour to the outgoing one on its oriented face.
  const fans = vertices.map(() => new Map<number, number>());
  for (const face of faces) {
    const n = face.length;
    if (n < 3 || new Set(face).size !== n) return false;
    for (let i = 0; i < n; i++) {
      const v = face[i]!, from = face[(i+n-1)%n]!, to = face[(i+1)%n]!;
      if (!Number.isInteger(v) || v < 0 || v >= vertices.length) return false;
      const fan = fans[v]!;
      if (fan.has(from)) return false; // repeated directed edge
      fan.set(from, to);
    }
  }
  // One cycle at every vertex guarantees reversed edge pairs and excludes
  // naked edges, disconnected fans and isolated vertices. Reject multiple shells.
  const reached = new Set([0]);
  for (const v of reached) {
    const fan = fans[v]!;
    if (fan.size < 3 || !vertices[v]!.every(Number.isFinite)) return false;
    const start = fan.keys().next().value!;
    let next = start;
    for (let i = 0; i < fan.size; i++) {
      reached.add(next);
      const to = fan.get(next);
      if (to === undefined || (to === start && i < fan.size-1)) return false;
      next = to;
    }
    if (next !== start) return false;
  }
  return reached.size === vertices.length;
}
