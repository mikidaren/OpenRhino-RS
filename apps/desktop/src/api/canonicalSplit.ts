import type { CanonicalBody, CanonicalPlane, CanonicalReply } from "./canonicalKernel";

export type SplitRequest = {
  protocolVersion: 1; unit: "m"; op: "splitThickness"; body: CanonicalBody;
  z: number; lowerShellId: string; upperShellId: string;
};
type Kind = "shell" | "vertex" | "edge" | "coedge" | "loop" | "face";
type RecordId = { id: string; kind: Kind; half: "lower" | "upper" };
export type SplitIdentity = {
  preserved: RecordId[];
  split: { source: string; kind: Kind; lower: string; upper: string }[];
  created: RecordId[];
};
type Part = Extract<CanonicalReply, { ok: true }>;
type Success = {
  protocolVersion: 1; unit: "m"; ok: true;
  lower: Part; upper: Part; identity: SplitIdentity;
};
export type SplitReply = Success | Extract<CanonicalReply, { ok: false }>;

function inventory(body: CanonicalBody) {
  const result = new Map<string,Kind>();
  const add = (kind: Kind, rows: { id: string }[]) => {
    for (const { id } of rows) {
      if (typeof id !== "string" || !id || result.has(id)) throw Error("duplicate or missing ID");
      result.set(id,kind);
    }
  };
  add("shell",[body.shell]);
  add("vertex",body.vertices);
  add("edge",body.edges);
  add("coedge",body.coedges);
  add("loop",body.loops);
  add("face",body.faces);
  return result;
}

// A bijection by kind alone would accept two swapped wall successors.
// Cross-check only explicit links; new cut entities have no source ID.
function links(source: CanonicalBody, part: CanonicalBody, map: Map<string,string>) {
  const faces = new Map(part.faces.map(f => [f.id,new Set(f.loops)]));
  const coedges = new Map(part.coedges.map(c => [c.id,c.edge]));
  return source.faces.every(f => {
    const target = map.get(f.id);
    if (!target) return true;
    const loops = faces.get(target);
    return loops?.size === f.loops.length && f.loops.every(id => loops.has(map.get(id)!));
  }) && source.coedges.every(c => !map.has(c.id) || coedges.get(map.get(c.id)!) === map.get(c.edge));
}

// Check exact coverage, not a naming convention: any entity may have an opaque ID.
function covers(source: CanonicalBody, { lower, upper, identity }: Success) {
  const original = inventory(source);
  const before = new Map(original);
  const lo = inventory(lower.body), hi = inventory(upper.body);
  for (const id of lo.keys()) if (hi.has(id)) return false;
  const take = (map: Map<string,Kind>, id: string, kind: Kind) =>
    map.get(id) === kind && map.delete(id);
  function target({ half, id, kind }: RecordId) {
    return half === "lower" ? take(lo,id,kind) : half === "upper" && take(hi,id,kind);
  }
  const complete = Array.isArray(identity.preserved) && Array.isArray(identity.split) && Array.isArray(identity.created) &&
    identity.preserved.every(r => take(before,r.id,r.kind) && target(r)) &&
    identity.created.every(r => !original.has(r.id) && target(r)) &&
    identity.split.every(r => !original.has(r.lower) && !original.has(r.upper) &&
      take(before,r.source,r.kind) && take(lo,r.lower,r.kind) && take(hi,r.upper,r.kind)) &&
    !before.size && !lo.size && !hi.size;
  if (!complete || source.shell.topFace !== upper.body.shell.topFace) return false;
  const map = { lower:new Map<string,string>(), upper:new Map<string,string>() };
  for (const r of identity.preserved) map[r.half].set(r.id,r.id);
  for (const r of identity.split) {
    map.lower.set(r.source,r.lower);
    map.upper.set(r.source,r.upper);
  }
  return links(source,lower.body,map.lower) && links(source,upper.body,map.upper);
}

function derived(part: Part) {
  const { localMesh:m, localTopology:t, body, triangleFaceIds:owners } = part;
  const points = (rows: number[][]) => Array.isArray(rows) && rows.length > 0 &&
    rows.every(row => Array.isArray(row) && row.length === 3 && row.every(Number.isFinite));
  const faces = new Set(body.faces.map(f => f.id));
  const rendered = new Set(owners);
  return part.protocolVersion === 1 && part.unit === "m" && part.ok === true &&
    faces.size === t.faces.length && faces.size === rendered.size &&
    t.faces.every(f => rendered.has(f.faceId) && faces.delete(f.faceId)) &&
    points(m.positions) && points(m.normals) && points(m.edges) && m.normals.length === m.positions.length &&
    m.indices.every(i => Number.isInteger(i) && i >= 0 && i < m.positions.length);
}

export function matchesSplit(req: SplitRequest, out: Success, matches:
  (expected: [string,CanonicalPlane], part: Part) => boolean) {
  const frame = req.body.placement;
  const origin = { ...frame.origin };
  for (const k of ["x","y","z"] as const) origin[k] += frame.normal[k] * req.z;
  const { lowerShellId:lo, upperShellId:hi } = req;
  return !("body" in out) && lo !== hi && [lo,hi].every(id => typeof id === "string" &&
    /^[A-Za-z0-9_.:-]{1,128}$/.test(id) && id !== req.body.shell.id) &&
    matches([lo,frame],out.lower) && matches([hi,{ ...frame, origin }],out.upper) &&
    derived(out.lower) && derived(out.upper) && covers(req.body,out);
}
