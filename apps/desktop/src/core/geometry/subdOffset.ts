import { addPt, crossPt, dotPt, lengthPt, scalePt, subPt, type Pt } from "./math";
import { cloneSubDCage, subdivisionEdgeKey, type SubDCage } from "./subd";
import { readSoftCreases } from "./subdSoftCrease";

export interface ControlOffsetOptions {
  offset: "ControlPoints";
  distance: number;
  solid?: false;
  bothSides?: boolean;
}
type Cage = SubDCage & { materialId?: string };

// An oriented manifold vertex link is one cycle (interior) or one path
// (boundary). Edge counts alone do not reject two fans sharing a point.
function checkLink(link: Map<number,number>) {
  const incoming = new Set(link.values());
  const starts = [...link.keys()].filter(k => !incoming.has(k));
  if (!link.size || incoming.size !== link.size || starts.length > 1)
    throw Error("OffsetSubD: isolated vertex or non-manifold vertex fan.");
  const start = starts[0] ?? link.keys().next().value!;
  let v = start;
  while (link.has(v)) {
    const next = link.get(v)!;
    link.delete(v);
    v = next;
  }
  if (link.size || (starts.length === 0 && v !== start))
    throw Error("OffsetSubD: disconnected incident faces.");
}

function controlNormals(cage: SubDCage) {
  const { vertices, faces } = cage;
  if (!faces.length || vertices.some(p => p.length !== 3 || !p.every(Number.isFinite)))
    throw Error("OffsetSubD: expected finite control vertices and nonempty faces.");
  const links = vertices.map(() => new Map<number,number>());
  const sums: Pt[] = vertices.map(() => [0,0,0]);
  const edges = new Set<string>();
  const normals = faces.map(face => {
    if ((face.length !== 3 && face.length !== 4) || new Set(face).size !== face.length ||
        face.some(i => !Number.isInteger(i) || i < 0 || i >= vertices.length))
      throw Error("OffsetSubD: select an oriented triangle/quad control cage.");
    const anchor = vertices[face[0]];
    let area: Pt = [0,0,0];
    face.forEach((v,i) => {
      const prev = face[(i + face.length - 1) % face.length], next = face[(i+1) % face.length];
      if (links[v].has(prev)) throw Error("OffsetSubD: non-manifold or inconsistent edge winding.");
      links[v].set(prev,next);
      edges.add(subdivisionEdgeKey(v,next));
      // Translation-invariant oriented area vector (twice projected area).
      area = addPt(area, crossPt(subPt(vertices[v],anchor), subPt(vertices[next],anchor)));
    });
    const size = lengthPt(area);
    if (!(size > 0 && Number.isFinite(size))) throw Error("OffsetSubD: degenerate control face.");
    for (const v of face) sums[v] = addPt(sums[v],area);
    return scalePt(area,1/size);
  });
  links.forEach(checkLink);
  if (cage.creases?.some(([a,b]) => !edges.has(subdivisionEdgeKey(a,b))) ||
      (cage.softCreases && !readSoftCreases(cage.softCreases,faces,cage.creases ?? [])))
    throw Error("OffsetSubD: invalid crease topology.");
  const directions = sums.map(v => {
    const n = lengthPt(v);
    if (!(n > 0 && Number.isFinite(n))) throw Error("OffsetSubD: ambiguous vertex normal.");
    return scalePt(v,1/n);
  });
  faces.forEach((face,i) => {
    if (face.some(v => !(dotPt(normals[i],directions[v]) > 1e-10)))
      throw Error("OffsetSubD: normal outside the local face fan.");
  });
  return { normals, directions };
}

// A corner's signed projected area along a linear motion is quadratic.
// Check the interior minimum too: shrinking through zero and expanding
// inside-out can leave the final face orientation looking valid.
function checkSweep(source: Cage, moved: Pt[], normals: Pt[]) {
  source.faces.forEach((face,i) => {
    const projected = (x:Pt,y:Pt) => dotPt(crossPt(x,y),normals[i]);
    face.forEach((v,j) => {
      const p = face[(j+1) % face.length], q = face[(j+face.length-1) % face.length];
      const a = subPt(source.vertices[p],source.vertices[v]), b = subPt(source.vertices[q],source.vertices[v]);
      const endA = subPt(moved[p],moved[v]), endB = subPt(moved[q],moved[v]);
      const da = subPt(endA,a), db = subPt(endB,b);
      const threshold = 1e-12 * lengthPt(a) * lengthPt(b);
      const linear = projected(da,b) + projected(a,db), quadratic = projected(da,db);
      let minimum = Math.min(projected(a,b),projected(endA,endB));
      if (quadratic > 0 && linear < 0 && -linear < 2*quadratic) {
        const t = -linear/(2*quadratic);
        minimum = Math.min(minimum,projected(addPt(a,scalePt(da,t)),addPt(b,scalePt(db,t))));
      }
      if (!(minimum > threshold && Number.isFinite(minimum)))
        throw Error("OffsetSubD: non-convex, folded or collapsed face during offset.");
    });
  });
}

/** Rhino 9 OffsetSubD / ControlPoints subset. Signed vertex travel along
 * area-weighted control normals, not an exact limit-surface distance.
 * Local regularity checks do not rule out distant self-intersections.
 * https://docs.mcneel.com/rhino/9/help/en-us/commands/offsetsubd.htm */
export function offsetSubDControlPoints(source: Cage, options: ControlOffsetOptions): Cage[] {
  if (options?.offset !== "ControlPoints" || (options.solid !== undefined && options.solid !== false) ||
      (options.bothSides !== undefined && typeof options.bothSides !== "boolean") ||
      Object.keys(options).some(k => !["offset","distance","solid","bothSides"].includes(k)))
    throw Error("OffsetSubD: only ControlPoints, Solid=No and optional BothSides are supported.");
  const d = options.distance;
  if (!Number.isFinite(d) || d === 0) throw Error("OffsetSubD: enter a finite nonzero distance.");
  const { normals, directions } = controlNormals(source);
  return (options.bothSides ? [d,-d] : [d]).map(distance => {
    const moved = source.vertices.map((v,i) => {
      const step = scalePt(directions[i],distance);
      const result = addPt(v,step);
      const error = lengthPt(subPt(subPt(result,v),step));
      if (!result.every(Number.isFinite) || !(error <= 1e-7*Math.abs(distance)))
        throw Error("OffsetSubD: distance is outside the coordinate precision range.");
      return result;
    });
    checkSweep(source,moved,normals);
    const copy: Cage = cloneSubDCage(source);
    if (source.materialId !== undefined) copy.materialId = source.materialId;
    copy.name = source.name + " Offset";
    copy.vertices = moved;
    return copy;
  });
}
