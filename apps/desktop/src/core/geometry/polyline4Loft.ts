import { addEdge } from "./meshBuilders";
import type { CurveData, TriMeshData } from "../../types/blueprint";
import { addPt, crossPt, emptyMeshData, lengthPt, scalePt, subPt, toPt, type Pt } from "./math";

// Mirrors the Rust opt-in gate. No seam search, reordering or implicit closing.
function sections(curves: CurveData[]): Pt[][] {
  const n = curves[0]?.points.length ?? 0;
  if (curves.length !== 4 || n < 3 || n > 144 ||
      curves.some(c => c.kind !== "Polyline" || !c.closed || c.points.length !== n)) {
    throw Error("Use four closed Polyline rings with the same 3–144 corners.");
  }
  const rows = curves.map(c => c.points.map(toPt));
  if (rows.some(row => row.some(p => p[2] !== row[0][2] ||
      !p.every(x => Number.isFinite(x) && Math.abs(x) <= 10000)))) {
    throw Error("Use horizontal rings within ±10000 model units.");
  }
  // Increasing/decreasing Bezier control heights guarantee monotone V.
  const [a,b,c,d] = rows.map(r => r[0][2]);
  const z = [a, (-5*a+18*b-9*c+2*d)/6, (2*a-9*b+18*c-5*d)/6, d];
  if (z.slice(1).some((v,i) => (v-z[i])*Math.sign(d-a) <= 1e-6)) {
    throw Error("Use ordered, more evenly spaced heights.");
  }
  const base = rows[0];
  let winding = 0;
  for (let i=0; i<n; i++) {
    const next = (i+1)%n, edge = subPt(base[next],base[i]);
    for (let j=0; j<n; j++) {
      if (j===i || j===next) continue;
      const turn = crossPt(edge,subPt(base[j],base[i]))[2];
      winding ||= Math.sign(turn);
      if (turn*winding <= 1e-10) throw Error("Use strictly convex rings without duplicate corners.");
    }
  }
  const sizes = rows.map(r => lengthPt(subPt(r[1],r[0])));
  if (Math.max(...sizes) > 2.00000001*Math.min(...sizes)) throw Error("Limit largest/smallest scale to 2.");
  rows.forEach((row,j) => {
    const k = sizes[j]/sizes[0];
    row.forEach((p,i) => {
      const expected = scalePt(subPt(base[i],base[0]),k);
      if (lengthPt(subPt(subPt(p,row[0]),expected)) > 1e-8) {
        throw Error("Align first corners and winding. Only translations and uniform scales are supported.");
      }
    });
  });
  return rows;
}

// Degree-one U and a cubic through V = 0, 1/3, 2/3, 1. This emits
// only the sampled open side mesh, never a browser B-Rep.
export function polyline4Loft(curves: CurveData[], U: number, V: number): TriMeshData {
  const rows = sections(curves), n = rows[0].length;
  if (n > 128 && (U !== n || V % 3 !== 0 || U * V > 128 * 128)) {
    throw Error("For 129–144 corners set U samples to the corner count and V samples to a multiple of 3 (e.g. 24), with U × V ≤ 16384.");
  }
  if (!Number.isInteger(U) || !Number.isInteger(V) || U < 3 || V < 3 || (n <= 128 && U > 128) || V > 128) {
    throw Error("Use at least 3 samples per axis, up to 128 for standard grids.");
  }
  const mesh = emptyMeshData("NurbsLoft"), stride = V+1;
  // Uniform section coordinates t = 0, 1, 2, 3. Derivatives are scaled
  // by positive constants relative to UV, which cancel in unit normals.
  const mix = (p: Pt[], weights: number[]) =>
    p.reduce<Pt>((sum, v, k) => addPt(sum, scalePt(v, weights[k])), [0, 0, 0]);
  const basis = Array.from({length: V+1}, (_, j) => {
    const t = 3*j/V;
    const w = [-(t-1)*(t-2)*(t-3)/6, t*(t-2)*(t-3)/2, -t*(t-1)*(t-3)/2, t*(t-1)*(t-2)/6];
    const dw = [(-3*t*t+12*t-11)/6, (3*t*t-10*t+6)/2, (-3*t*t+8*t-3)/2, (3*t*t-6*t+2)/6];
    return { w, dw };
  });
  for (let i=0; i<=U; i++) {
    const x = i*n/U, col = Math.min(n-1,Math.floor(x)), f = x-col;
    const du = rows.map(r => subPt(r[(col+1)%n],r[col]));
    const q = rows.map((r,k) => i===U ? r[0] : addPt(r[col],scalePt(du[k],f)));
    for (let j=0; j<=V; j++) {
      const { w, dw } = basis[j];
      const normal = crossPt(mix(du,w),mix(q,dw));
      const length = lengthPt(normal);
      if (!(length>0)) throw Error("Singular loft normal.");
      mesh.positions.push(mix(q,w));
      mesh.normals.push(scalePt(normal,1/length));
      const a = i*stride+j, b = a+stride;
      if (i<U && j<V) mesh.indices.push(a,b,b+1,a,b+1,a+1);
      // A mesh accepted here must also retain distinct levels and
      // horizontal edges after native f32 storage.
      const p = mesh.positions[a], prev = mesh.positions[a-stride];
      if ((j && Math.fround(p[2]) === Math.fround(mesh.positions[a-1][2])) ||
          (i && Math.fround(p[0]) === Math.fround(prev[0]) && Math.fround(p[1]) === Math.fround(prev[1]))) {
        throw Error("Samples collapse at native precision.");
      }
      if (j) addEdge(mesh, mesh.positions[a-1], p);
    }
  }
  for (let j=0; j<=V; j++) for (let i=0; i<U; i++) {
    const a = i*stride+j;
    addEdge(mesh, mesh.positions[a], mesh.positions[a+stride]);
  }
  return mesh;
}
