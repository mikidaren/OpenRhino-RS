import { Quaternion, Vector3 } from "three";
import type { Instance, Point } from "./archive";

export type Site = [Vector3, Vector3] | [Vector3, Vector3, Vector3];
export type ScatterOptions = {
  density: number;
  spacing: number;
  minScale: number;
  maxScale: number;
  spin: boolean;
  seed: number;
  align: boolean;
};
export type Sample = Pick<Instance, "point" | "plane" | "scale" | "angle">;

// Use a separate stream for appearance so changing scale never changes the planting plan.
function random(seed: number) {
  return () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  };
}

function clearance(distance: number, existing: Point[]) {
  const cells = new Map<string, Vector3[]>();
  const cell = (value: number) => Math.floor(value / distance);
  function add(p: Vector3) {
    const key = [cell(p.x), cell(p.y), cell(p.z)].join(",");
    const bucket = cells.get(key);
    if (bucket) bucket.push(p);
    else cells.set(key, [p]);
  }
  for (const point of existing) add(new Vector3(...point));
  return (p: Vector3) => {
    const x = cell(p.x),
      y = cell(p.y),
      z = cell(p.z);
    for (let i = x - 1; i <= x + 1; i++)
      for (let j = y - 1; j <= y + 1; j++)
        for (let k = z - 1; k <= z + 1; k++) {
          const bucket = cells.get([i, j, k].join(","));
          if (bucket?.some((q) => p.distanceToSquared(q) < distance * distance)) return false;
        }
    add(p);
    return true;
  };
}

export function scatter(sites: Site[], unit: number, opts: ScatterOptions, existing: Point[]) {
  let total = 0;
  const area = sites[0]?.length === 3;
  const pieces = sites
    .map(([origin, b, c]) => {
      const u = b.clone().sub(origin);
      const v = c?.clone().sub(origin);
      const normal = v && u.clone().cross(v);
      const weight = normal ? normal.length() / 2 : u.length();
      total += weight;
      return { origin, u, v, normal: normal?.normalize(), end: total, weight };
    })
    .filter((p) => p.weight > 0);
  const requested = Math.round(total * unit * (area ? unit : 1) * opts.density);
  const samples: Sample[] = [];
  const place = random(opts.seed),
    appearance = random(opts.seed ^ 0x276b92fd);
  const free = opts.spacing ? clearance(opts.spacing / unit, existing) : () => true;
  const up = new Vector3(0, 0, 1);
  const attempts = area ? requested * 10 : requested;
  for (let i = 0; i < attempts && samples.length < requested; i++) {
    const at = total * (area ? place() : (i + 0.5) / requested);
    let lo = 0,
      hi = pieces.length - 1;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (pieces[mid].end <= at) lo = mid + 1;
      else hi = mid;
    }
    const { origin, u, v, normal, end, weight } = pieces[lo];
    const p = origin.clone();
    if (v) {
      let a = place(),
        b = place();
      if (a + b > 1) {
        a = 1 - a;
        b = 1 - b;
      }
      p.addScaledVector(u, a).addScaledVector(v, b);
    } else p.addScaledVector(u, (at - (end - weight)) / weight);
    if (!free(p)) continue;
    const pose = new Quaternion();
    if (opts.align && normal) pose.setFromUnitVectors(up, normal);
    const scale = opts.minScale + (opts.maxScale - opts.minScale) * appearance();
    samples.push({
      point: p.toArray(),
      plane: pose.toArray(),
      angle: 360 * appearance() * Number(opts.spin),
      scale,
    });
  }
  return { requested, samples };
}
