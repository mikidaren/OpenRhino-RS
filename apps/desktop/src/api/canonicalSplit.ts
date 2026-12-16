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

type CoedgeTable = ReadonlyMap<string,CanonicalBody["coedges"][number]>;

function loopCycle(uses:CoedgeTable, first:string) {
  const path = new Set<string>();
  let id = first;
  while (!path.has(id)) {
    const use = uses.get(id);
    if (!use) return null;
    path.add(id);
    id = use.next;
  }
  return id === first ? path : null;
}

// Check directed graph links, not positions or row order. A terminal
// reference missing from the identity map has been copied at this cut; it
// cannot point at an ID already claimed by a preserved or split record.
function links(source: CanonicalBody, part: CanonicalBody, map: Map<string,string>) {
  const faces = new Map(part.faces.map(f => [f.id,new Set(f.loops)]));
  const vertices = new Set(part.vertices.map(v => v.id));
  const edges = new Map(part.edges.map(e => [e.id,e]));
  const coedges = new Map(part.coedges.map(c => [c.id,c]));
  const sourceUses = new Map(source.coedges.map(c => [c.id,c]));
  const loops = new Map(part.loops.map(l => [l.id,l]));
  const claimed = new Set(map.values());
  const created = new Map<string,string>();
  function ref(from:string,to:string) {
    const target = map.get(from) ?? created.get(from);
    if (target !== undefined) return target === to;
    if (claimed.has(to)) return false;
    // A created reference has no predecessor identity in the reply, but
    // all links to the copy of a terminal record must agree in this half.
    created.set(from,to);
    claimed.add(to);
    return true;
  }
  return source.faces.every(f => {
    const target = map.get(f.id);
    if (!target) return true;
    const rims = faces.get(target);
    return rims?.size === f.loops.length && f.loops.every(id => rims.has(map.get(id)!));
  }) && source.edges.every(e => {
    const target = map.get(e.id);
    if (!target) return true;
    const edge = edges.get(target);
    return !!edge && vertices.has(edge.start) && vertices.has(edge.end) &&
      ref(e.start,edge.start) && ref(e.end,edge.end);
  }) && source.coedges.every(c => {
    const target = map.get(c.id);
    if (!target) return true;
    const use = coedges.get(target);
    return !!use && use.reversed === c.reversed && use.edge === map.get(c.edge) &&
      coedges.has(use.next) && ref(c.next,use.next) && use.twin === map.get(c.twin);
  }) && source.loops.every(l => {
    const target = map.get(l.id);
    if (!target) return true;
    const loop = loops.get(target);
    if (!loop || loop.inner !== l.inner) return false;
    // Re-rooting a seam is fine. Moving this durable loop ID to a
    // different cycle (e.g. the other hole on the same cap) is not.
    const before = loopCycle(sourceUses,l.first), after = loopCycle(coedges,loop.first);
    return !!before && !!after && before.size === after.size &&
      [...before].every(id => {
        const successor = map.get(id) ?? created.get(id);
        return successor !== undefined && after.has(successor);
      });
  });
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
