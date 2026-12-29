import { Matrix4, Vector3 } from "three";
export type Aperture = { width: number; height: number; base: number };
export type StepRow = { type: string; args: string[] };
// Read the void itself, not its narrower frame or oversized cutting depth.
// Accept only rectangular vertical cutters with a proved placement.
export function aperture(
  rows: Map<string, StepRow>,
  id: string,
  scale: number,
): Aperture | undefined {
  if (!Number.isFinite(scale) || scale <= 0) return;
  const args = (key: string) => rows.get(key)?.args ?? [];
  function vector(key: string) {
    const v = args(key)[0]?.slice(1, -1).split(",").map(Number);
    if (v?.length === 3 && v.every(Number.isFinite)) return new Vector3(...v);
  }
  const transform = new Matrix4();
  const chain = new Set<string>();
  for (let key = args(id)[5]; key && key !== "$"; key = args(key)[0]) {
    if (chain.has(key) || chain.size > 128) return;
    chain.add(key);
    const [o, z, x] = args(args(key)[1]);
    const origin = vector(o),
      normal = z === "$" ? new Vector3(0, 0, 1) : vector(z),
      ref = x === "$" ? new Vector3(1, 0, 0) : vector(x);
    if (!origin || !normal || !ref) return;
    if (normal.lengthSq() < 1e-24 || ref.lengthSq() < 1e-24) return;
    const axis = normal.clone().cross(ref);
    if (axis.lengthSq() < 1e-24) return;
    const y = axis.normalize();
    transform.premultiply(
      new Matrix4()
        .makeBasis(y.clone().cross(normal).normalize(), y, normal.normalize())
        .setPosition(origin),
    );
  }
  const shape = args(id)[6],
    stack = [shape],
    seen = new Set<string>();
  const vertices: Vector3[] = [];
  while (stack.length) {
    const key = stack.pop()!;
    if (seen.has(key)) continue;
    seen.add(key);
    const row = rows.get(key);
    if (!row) continue;
    if (row.type === "IFCCARTESIANPOINT") {
      const v = vector(key);
      if (v) vertices.push(v.applyMatrix4(transform).multiplyScalar(scale));
      continue;
    }
    const refs =
      row.type === "IFCSHAPEREPRESENTATION"
        ? row.args[3]
        : row.type === "IFCPRODUCTDEFINITIONSHAPE"
          ? row.args[2]
          : row.args[0];
    for (const child of refs?.match(/#\d+/g) ?? []) stack.push(child);
  }
  const corners = [
    ...new Map(vertices.map((v) => [v.toArray().join(","), v])).values(),
  ];
  if (corners.length !== 8) return;
  const zs = corners.map((p) => p.z);
  if (zs.some((z) => !Number.isFinite(z))) return;
  const base = Math.min(...zs),
    top = Math.max(...zs);
  const bottom = corners.filter((p) => Math.abs(p.z - base) < 1e-7);
  if (
    bottom.length !== 4 ||
    !bottom.every((p) =>
      corners.some(
        (q) =>
          Math.abs(q.z - top) < 1e-7 && Math.hypot(q.x - p.x, q.y - p.y) < 1e-7,
      ),
    )
  )
    return;
  const [a, b, c] = bottom
    .slice(1)
    .map((v) => v.distanceTo(bottom[0]))
    .sort((x, y) => x - y);
  if (![a, b, c].every(Number.isFinite)) return;
  if (Math.abs(Math.hypot(a, b) - c) > 1e-7) return;
  const u = new Vector3().setFromMatrixColumn(transform, 0);
  const widths = bottom.map((p) => p.dot(u));
  const width = Math.max(...widths) - Math.min(...widths);
  if (!Number.isFinite(width) || width <= 1e-9) return;
  if (Math.min(Math.abs(width - a), Math.abs(width - b)) > 1e-7) return;
  const height = top - base;
  if (!Number.isFinite(height) || height <= 1e-9) return;
  if (![base, top].every(Number.isFinite)) return;
  return {
    width,
    height,
    base,
  };
}
