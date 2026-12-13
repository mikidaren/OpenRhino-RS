import type { SubDCage } from "./subd";

type Edge = readonly [number, number];
const key = (a: number, b: number) => a < b ? a + ":" + b : b + ":" + a;

/** A single strip between two explicitly ordered, disjoint naked chains.
 * Edge order fixes the start/seam; individual edge directions may be arbitrary.
 * Reverse the second traversal if necessary, retaining the seam on closed loops.
 * This is not face bridging, cross-object joining or multi-segment interpolation. */
export function bridgeSubDChains<T extends SubDCage>(
  source: T, first: readonly Edge[], second: readonly Edge[],
  options: { segments: number; join: boolean },
): { cage: T; faceIds: number[] } {
  if (options?.segments !== 1 || options.join !== true ||
      Object.keys(options).some(k => k !== "segments" && k !== "join")) {
    throw new Error("Bridge supports only Segments=1, Join=Yes, no additional options");
  }
  if (!first.length || first.length !== second.length) {
    throw new Error("Select two nonempty chains of equal edge count");
  }
  const selected = new Set([...first, ...second].flat());
  const edges = new Map<string, number[]>();
  const fans = new Map<number, Map<number, number[]>>();
  for (const face of source.faces) {
    if (!face.some(v => selected.has(v))) continue;
    if (face.length < 3 || new Set(face).size !== face.length ||
        face.some(v => !Number.isInteger(v) || !source.vertices[v]?.every(Number.isFinite))) {
      throw new Error("Invalid incident cage face");
    }
    face.forEach((v, i) => {
      const next = face[(i + 1) % face.length];
      const id = key(v, next);
      const owners = edges.get(id) ?? [];
      owners.push(v);
      edges.set(id, owners);
      if (!selected.has(v)) return;
      const prev = face[(i + face.length - 1) % face.length];
      const fan = fans.get(v) ?? new Map<number, number[]>();
      fan.set(prev, [...(fan.get(prev) ?? []), next]);
      fan.set(next, [...(fan.get(next) ?? []), prev]);
      fans.set(v, fan);
    });
  }
  // A naked manifold vertex has one connected path of incident face corners.
  for (const v of selected) {
    const fan = fans.get(v);
    if (!fan) throw new Error("Unknown vertex in Bridge selection");
    let ends = 0;
    for (const n of fan.keys()) {
      const owners = edges.get(key(v, n))!;
      if (owners.length === 1) ends++;
      else if (owners.length !== 2 || owners[0] === owners[1]) {
        throw new Error("Non-manifold or inconsistently wound cage");
      }
    }
    const seen = new Set<number>();
    const stack = [fan.keys().next().value!];
    while (stack.length) {
      const n = stack.pop()!;
      if (seen.has(n)) continue;
      seen.add(n);
      stack.push(...fan.get(n)!);
    }
    if (ends !== 2 || seen.size !== fan.size) throw new Error("Expected a manifold boundary vertex");
  }

  function chain(input: readonly Edge[]) {
    const [u, v] = input[0];
    const path = input.length > 1 && input[1].includes(u) ? [v, u] : [u, v];
    for (let i = 1; i < input.length; i++) {
      const [a, b] = input[i];
      const end = path[i];
      if (a !== end && b !== end) throw new Error("Select consecutive edges in order");
      path.push(a === end ? b : a);
    }
    const closed = path[0] === path[input.length];
    if ((closed && input.length < 3) || new Set(path).size !== path.length - Number(closed)) {
      throw new Error("Repeated vertex in boundary chain");
    }
    const forward = edges.get(key(u, v))?.[0] === path[0];
    for (let i = 0; i < input.length; i++) {
      const owners = edges.get(key(path[i], path[i + 1]));
      if (owners?.length !== 1 || (owners[0] === path[i]) !== forward) {
        throw new Error("Bridge requires consistently oriented naked edges");
      }
    }
    return { path, closed, forward };
  }
  const a = chain(first), b = chain(second);
  const left = new Set(a.path);
  if (a.closed !== b.closed || b.path.some(v => left.has(v))) {
    throw new Error("Expected disjoint chains, both open or both closed");
  }
  if (a.forward === b.forward) b.path.reverse();
  for (let i = 0; i < a.path.length; i++) {
    if (edges.has(key(a.path[i], b.path[i]))) throw new Error("Bridge connector already exists");
  }
  const faces = source.faces.map(f => [...f]);
  const faceIds: number[] = [];
  for (let i = 0; i < first.length; i++) {
    const quad = [a.path[i], a.path[i + 1], b.path[i + 1], b.path[i]];
    if (a.forward) quad.reverse();
    // The two triangle normals must agree: reject collapsed or folded strips.
    const [p, q, r, s] = quad.map(v => source.vertices[v]);
    const normal = (x: number[], y: number[]) => {
      const u = x.map((c, j) => c - p[j]), v = y.map((c, j) => c - p[j]);
      return [u[1]*v[2] - u[2]*v[1], u[2]*v[0] - u[0]*v[2], u[0]*v[1] - u[1]*v[0]];
    };
    const n = normal(q, r), m = normal(r, s);
    const dot = n.reduce((sum, c, j) => sum + c * m[j], 0);
    if (!(dot > 0 && Number.isFinite(dot))) throw new Error("Collapsed or folded Bridge quad; check seam alignment");
    faceIds.push(faces.push(quad) - 1);
  }
  const cage: T = {
    ...source, faces, color: [...source.color],
    vertices: source.vertices.map(([x, y, z]) => [x, y, z]),
  };
  if (source.creases) cage.creases = source.creases.map(([u, v]) => [u, v]);
  return { cage, faceIds };
}
