import { officialCommands } from "./commandNames";
import { commands } from "./commands/structuralKaramba";
/*
 * Structural Karamba plug-in — pure TypeScript (Wave Q-28B1).
 * Deterministic browser port of Rust `structural_karamba_v9` (Karamba3D / ETH BRG):
 * 3D truss stiffness FEA, thrust-network vaults, embodied-carbon LCA, funicular
 * vault shells, timber gridshells and SIMP topology optimisation.
 */
import type { Tomo3DPlugin, PluginManifest } from "./sdk";
import type { CurveData, HeatmapMetadata, TriMeshData, Vec3 } from "../types/blueprint";
import { clampInt, emptyCurveData, emptyMeshData, finiteOr, positiveOr } from "../core/geometry/math";
import { makeBox, mergeMeshes } from "../core/geometry/meshBuilders";

type Rgb = [number, number, number];
type Pt = [number, number, number];
type Stop = readonly [number, Rgb];

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
const clampFinite = (v: number, lo: number, hi: number, fb: number): number => clamp(finiteOr(v, fb), lo, hi);
const heatMeta = (title: string, unit: string, maxValue: number, palette: "turbo" | "viridis"): HeatmapMetadata =>
  ({ title, unit, minValue: 0, maxValue, palette });
const toVec = (p: Pt): Vec3 => ({ x: p[0], y: p[1], z: p[2] });
const curve = (name: string, points: Vec3[]): CurveData => ({ ...emptyCurveData(), name, points });

/* ── 5-stop colormaps ─────────────────────────────────────────────────── */
const TURBO_STOPS: readonly Stop[] = [
  [0, [48, 18, 59]], [0.25, [40, 188, 235]], [0.5, [164, 252, 60]], [0.75, [251, 126, 33]], [1, [122, 4, 3]],
];
const VIRIDIS_STOPS: readonly Stop[] = [
  [0, [68, 1, 84]], [0.25, [59, 82, 139]], [0.5, [33, 145, 140]], [0.75, [94, 201, 98]], [1, [253, 231, 37]],
];

function sampleRamp(t: number, stops: readonly Stop[]): Rgb {
  const x = clampFinite(t, 0, 1, 0);
  for (let i = 1; i < stops.length; i += 1) {
    const [t1, c1] = stops[i];
    if (x <= t1) {
      const [t0, c0] = stops[i - 1];
      const f = t1 > t0 ? (x - t0) / (t1 - t0) : 0;
      return [Math.round(c0[0] + (c1[0] - c0[0]) * f), Math.round(c0[1] + (c1[1] - c0[1]) * f), Math.round(c0[2] + (c1[2] - c0[2]) * f)];
    }
  }
  const last = stops[stops.length - 1][1];
  return [last[0], last[1], last[2]];
}

export const colormapTurbo = (t: number): Rgb => sampleRamp(t, TURBO_STOPS);
export const colormapViridis = (t: number): Rgb => sampleRamp(t, VIRIDIS_STOPS);

/* ── mesh + solver helpers ───────────────────────────────────────────── */
function pushQuad(mesh: TriMeshData, a: Pt, b: Pt, c: Pt, d: Pt, color: Rgb): void {
  const base = mesh.positions.length;
  const u: Pt = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
  const v: Pt = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
  const nx = u[1] * v[2] - u[2] * v[1], ny = u[2] * v[0] - u[0] * v[2], nz = u[0] * v[1] - u[1] * v[0];
  const nl = Math.hypot(nx, ny, nz) || 1;
  for (const p of [a, b, c, d]) {
    mesh.positions.push([p[0], p[1], p[2]]);
    mesh.normals.push([nx / nl, ny / nl, nz / nl]);
    (mesh.vertexColors ??= []).push([color[0], color[1], color[2]]);
  }
  mesh.indices.push(base, base + 1, base + 2, base, base + 2, base + 3);
}

function pushPrism(mesh: TriMeshData, a: Pt, b: Pt, r: number, color: Rgb): void {
  const d: Pt = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
  const dl = Math.hypot(d[0], d[1], d[2]) || 1;
  const ref: Pt = Math.abs(d[2] / dl) < 0.9 ? [0, 0, 1] : [1, 0, 0];
  let u: Pt = [d[1] * ref[2] - d[2] * ref[1], d[2] * ref[0] - d[0] * ref[2], d[0] * ref[1] - d[1] * ref[0]];
  const ul = Math.hypot(u[0], u[1], u[2]) || 1;
  u = [u[0] / ul, u[1] / ul, u[2] / ul];
  const w: Pt = [d[1] * u[2] - d[2] * u[1], d[2] * u[0] - d[0] * u[2], d[0] * u[1] - d[1] * u[0]];
  const wl = Math.hypot(w[0], w[1], w[2]) || 1;
  const base = mesh.positions.length;
  for (const p of [a, b]) for (let k = 0; k < 4; k += 1) {
    const su = k === 0 || k === 3 ? -1 : 1, sv = k < 2 ? -1 : 1;
    mesh.positions.push([p[0] + r * (u[0] * su + (w[0] / wl) * sv), p[1] + r * (u[1] * su + (w[1] / wl) * sv), p[2] + r * (u[2] * su + (w[2] / wl) * sv)]);
    mesh.normals.push([u[0] * su, u[1] * su, u[2] * su]);
    (mesh.vertexColors ??= []).push([color[0], color[1], color[2]]);
  }
  const q = (i0: number, i1: number, i2: number, i3: number): void => { mesh.indices.push(base + i0, base + i1, base + i2, base + i0, base + i2, base + i3); };
  q(0, 1, 2, 3); q(7, 6, 5, 4); q(0, 4, 5, 1); q(1, 5, 6, 2); q(2, 6, 7, 3); q(3, 7, 4, 0);
}

function cgSolve(n: number, matvec: (x: Float64Array) => Float64Array, b: Float64Array, maxIter: number): Float64Array {
  const x = new Float64Array(n), r = new Float64Array(b), p = new Float64Array(b), ap = new Float64Array(n);
  let rs = 0;
  for (let i = 0; i < n; i += 1) rs += r[i] * r[i];
  const tol = Math.max(1e-20, rs * 1e-14);
  for (let it = 0; it < maxIter && rs > tol; it += 1) {
    ap.set(matvec(p));
    let pap = 0;
    for (let i = 0; i < n; i += 1) pap += p[i] * ap[i];
    if (!(pap > 0)) break;
    const alpha = rs / pap;
    let rs2 = 0;
    for (let i = 0; i < n; i += 1) { x[i] += alpha * p[i]; r[i] -= alpha * ap[i]; rs2 += r[i] * r[i]; }
    const beta = rs2 / rs;
    rs = rs2;
    for (let i = 0; i < n; i += 1) p[i] = r[i] + beta * p[i];
  }
  return x;
}

function denseMatvec(K: Float64Array, n: number): (x: Float64Array) => Float64Array {
  return (x: Float64Array): Float64Array => {
    const y = new Float64Array(n);
    for (let i = 0; i < n; i += 1) { let s = 0; for (let j = 0; j < n; j += 1) s += K[i * n + j] * x[j]; y[i] = s; }
    return y;
  };
}

function applyFixed(K: Float64Array, n: number, f: Float64Array, fixed: readonly number[]): void {
  for (const d of fixed) {
    for (let j = 0; j < n; j += 1) { K[d * n + j] = 0; K[j * n + d] = 0; }
    K[d * n + d] = 1;
    f[d] = 0;
  }
}

/* ── 3D truss direct-stiffness FEA ────────────────────────────────────── */
export interface TrussFeaOptions { span?: number; width?: number; depth?: number; bays?: number; loadKn?: number; materialCode?: number }
export interface TrussFeaResult {
  memberForcesKn: number[]; maxDeflectionMm: number; deflectionRatio: number; maxUtilization: number;
  totalMassKg: number; embodiedCarbonKg: number; heatmapMesh: TriMeshData;
}

const TRUSS_MATERIALS = [
  { name: "Steel S355", e: 210e6, fy: 355e3, rho: 7850, co2: 1.55 },
  { name: "Glulam GL28h", e: 13e6, fy: 28e3, rho: 480, co2: 0.31 },
  { name: "Alu 6061", e: 69e6, fy: 240e3, rho: 2700, co2: 8.2 },
] as const;

export function computeTrussFea3d(opts: TrussFeaOptions = {}): TrussFeaResult {
  const span = positiveOr(opts.span ?? 24, 24), width = positiveOr(opts.width ?? 4, 4), depth = positiveOr(opts.depth ?? 2.4, 2.4);
  const bays = clampInt(opts.bays ?? 8, 2, 16), loadKn = positiveOr(opts.loadKn ?? 120, 120);
  const mat = TRUSS_MATERIALS[clampInt(opts.materialCode ?? 0, 0, 2)];
  const nSt = bays + 1, nNode = 3 * nSt, nDof = 3 * nNode;
  const pos: Pt[] = [];
  for (let i = 0; i < nSt; i += 1) {
    const x = (span * i) / bays;
    pos.push([x, -width / 2, 0], [x, width / 2, 0], [x, 0, depth]);
  }
  const members: [number, number][] = [];
  for (let i = 0; i < bays; i += 1) {
    const b0 = 3 * i, b1 = b0 + 1, tp = b0 + 2, n0 = b0 + 3, n1 = b0 + 4, nt = b0 + 5;
    members.push([b0, n0], [b1, n1], [tp, nt], [tp, n0], [tp, n1], [b0, n1], [b1, n0], [tp, b0], [tp, b1], [b0, b1]);
  }
  const last = 3 * bays;
  members.push([last, last + 1], [last + 2, last], [last + 2, last + 1]);
  const area = 4e-3, ea = mat.e * area;
  const K = new Float64Array(nDof * nDof), force = new Float64Array(nDof);
  for (const [ma, mb] of members) {
    const a = pos[ma], b = pos[mb];
    const d: Pt = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    const len = Math.hypot(d[0], d[1], d[2]) || 1;
    const c: Pt = [d[0] / len, d[1] / len, d[2] / len];
    const k = ea / len;
    const dof = (l: number): number => (l < 3 ? 3 * ma + l : 3 * mb + l - 3);
    for (let ii = 0; ii < 6; ii += 1) for (let jj = 0; jj < 6; jj += 1) {
      K[dof(ii) * nDof + dof(jj)] += ((ii < 3) === (jj < 3) ? 1 : -1) * k * c[ii % 3] * c[jj % 3];
    }
  }
  for (let i = 0; i < nSt; i += 1) force[3 * (3 * i + 2) + 2] -= loadKn / nSt;
  const fixed: number[] = [0, 1, 2, 3, 4, 5, 6, 7, 8];
  for (const nd of [last, last + 1]) fixed.push(3 * nd + 1, 3 * nd + 2);
  applyFixed(K, nDof, force, fixed);
  const u = cgSolve(nDof, denseMatvec(K, nDof), force, 3 * nDof);
  const memberForcesKn: number[] = [];
  let maxUtil = 0, mass = 0;
  for (const [ma, mb] of members) {
    const a = pos[ma], b = pos[mb];
    const d: Pt = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    const len = Math.hypot(d[0], d[1], d[2]) || 1;
    const c: Pt = [d[0] / len, d[1] / len, d[2] / len];
    const du: Pt = [u[3 * mb] - u[3 * ma], u[3 * mb + 1] - u[3 * ma + 1], u[3 * mb + 2] - u[3 * ma + 2]];
    const axial = (ea / len) * (c[0] * du[0] + c[1] * du[1] + c[2] * du[2]);
    memberForcesKn.push(axial);
    maxUtil = Math.max(maxUtil, Math.abs(axial) / (area * mat.fy));
    mass += mat.rho * area * len;
  }
  const heat = emptyMeshData("Truss Axial Stress Heatmap");
  for (let m = 0; m < members.length; m += 1) {
    const t = maxUtil > 0 ? Math.abs(memberForcesKn[m]) / (area * mat.fy * maxUtil) : 0;
    pushPrism(heat, pos[members[m][0]], pos[members[m][1]], 0.05, colormapTurbo(t));
  }
  let maxDisp = 0;
  for (let nd = 0; nd < nNode; nd += 1) maxDisp = Math.max(maxDisp, Math.hypot(u[3 * nd], u[3 * nd + 1], u[3 * nd + 2]));
  const maxDeflectionMm = maxDisp * 1000;
  heat.heatmapMeta = heatMeta("Truss Axial Stress Utilization", "%", Math.max(1, maxUtil * 100), "turbo");
  return {
    memberForcesKn, maxDeflectionMm, deflectionRatio: maxDeflectionMm / ((span * 1000) / 360),
    maxUtilization: maxUtil, totalMassKg: mass, embodiedCarbonKg: mass * mat.co2, heatmapMesh: heat,
  };
}

/* ── thrust-network vault (force density) ────────────────────────────── */
export interface ThrustNetworkOptions { spanX?: number; spanY?: number; nx?: number; ny?: number; loadKnM2?: number; forceDensity?: number }
export interface ThrustNetworkResult {
  heightsM: number[]; crownHeightM: number; horizontalThrustKn: number;
  maxCompressionMpa: number; shellVolumeM3: number; heatmapMesh: TriMeshData;
}

export function computeThrustNetworkVault(opts: ThrustNetworkOptions = {}): ThrustNetworkResult {
  const sx = positiveOr(opts.spanX ?? 24, 24), sy = positiveOr(opts.spanY ?? 24, 24);
  const nx = clampInt(opts.nx ?? 12, 3, 24), ny = clampInt(opts.ny ?? 12, 3, 24);
  const w = positiveOr(opts.loadKnM2 ?? 6, 6), q = positiveOr(opts.forceDensity ?? 18, 18);
  const dx = sx / nx, dy = sy / ny, n = (nx + 1) * (ny + 1);
  const id = (i: number, j: number): number => j * (nx + 1) + i;
  const L = new Float64Array(n * n), p = new Float64Array(n);
  const addEdge = (a: number, b: number, qe: number): void => {
    L[a * n + a] += qe; L[b * n + b] += qe; L[a * n + b] -= qe; L[b * n + a] -= qe;
  };
  for (let j = 0; j <= ny; j += 1) for (let i = 0; i <= nx; i += 1) {
    const a = id(i, j);
    p[a] += w * dx * dy;
    if (i < nx) addEdge(a, id(i + 1, j), j === 0 || j === ny ? 2 * q : q);
    if (j < ny) addEdge(a, id(i, j + 1), i === 0 || i === nx ? 2 * q : q);
  }
  applyFixed(L, n, p, [id(0, 0), id(nx, 0), id(0, ny), id(nx, ny)]);
  const z = cgSolve(n, denseMatvec(L, n), p, 6 * n);
  let crown = 0;
  for (const zz of z) crown = Math.max(crown, zz);
  const maxKnM = Math.max((2 * q * dx) / dy, (2 * q * dy) / dx);
  const heat = emptyMeshData("Thrust Network Heatmap");
  for (let j = 0; j < ny; j += 1) for (let i = 0; i < nx; i += 1) {
    const a = id(i, j), b = id(i + 1, j), c = id(i + 1, j + 1), d = id(i, j + 1);
    const x0 = -sx / 2 + i * dx, y0 = -sy / 2 + j * dy;
    const zc = (z[a] + z[b] + z[c] + z[d]) / 4;
    pushQuad(heat, [x0, y0, z[a]], [x0 + dx, y0, z[b]], [x0 + dx, y0 + dy, z[c]], [x0, y0 + dy, z[d]],
      colormapViridis(1 - zc / Math.max(0.01, crown)));
  }
  heat.heatmapMeta = heatMeta("Funicular Thrust Compression", "kN/m", Math.max(1, maxKnM), "viridis");
  return {
    heightsM: Array.from(z), crownHeightM: crown, horizontalThrustKn: 2 * q * Math.max(dx, dy),
    maxCompressionMpa: maxKnM / 120, shellVolumeM3: sx * sy * 0.12, heatmapMesh: heat,
  };
}

/* ── embodied carbon LCA ─────────────────────────────────────────────── */
export interface EmbodiedCarbonOptions { gfaM2?: number; floors?: number; spanM?: number; systemCode?: number }
export interface EmbodiedCarbonResult {
  carbonIntensityKgM2: number; totalCo2eTonnes: number; timberVsRcSavingsPct: number;
  riba2030Compliant: boolean; comparisonKgM2: number[];
}

export function computeEmbodiedCarbonLca(opts: EmbodiedCarbonOptions = {}): EmbodiedCarbonResult {
  const gfa = positiveOr(opts.gfaM2 ?? 4800, 4800), floors = clampInt(opts.floors ?? 6, 1, 60);
  const span = positiveOr(opts.spanM ?? 9, 9), sys = clampInt(opts.systemCode ?? 0, 0, 3);
  const fSpan = 1 + 0.035 * Math.max(0, span - 6), fHeight = 1 + 0.012 * Math.max(0, floors - 4);
  const comparisonKgM2 = [175, 285, 420, 495].map((base) => base * fSpan * fHeight);
  const carbonIntensityKgM2 = comparisonKgM2[sys];
  return {
    carbonIntensityKgM2, totalCo2eTonnes: (gfa * carbonIntensityKgM2) / 1000,
    timberVsRcSavingsPct: (1 - carbonIntensityKgM2 / comparisonKgM2[2]) * 100,
    riba2030Compliant: carbonIntensityKgM2 <= 500, comparisonKgM2,
  };
}

/* ── funicular vault shell ───────────────────────────────────────────── */
export interface FunicularVaultOptions {
  spanX?: number; spanY?: number; nx?: number; ny?: number; loadKnM2?: number; forceDensity?: number; oculusRatio?: number;
}
export interface FunicularVaultResult {
  mesh: TriMeshData; heatmapMesh: TriMeshData; ribCurves: CurveData[]; crownHeightM: number;
  horizontalThrustKn: number; embodiedCarbonKg: number; shellVolumeM3: number;
}

export function generateFunicularVaultShell(opts: FunicularVaultOptions = {}): FunicularVaultResult {
  const sx = positiveOr(opts.spanX ?? 28, 28), sy = positiveOr(opts.spanY ?? 24, 24);
  const nx = clampInt(opts.nx ?? 14, 4, 24), ny = clampInt(opts.ny ?? 12, 4, 24);
  const w = positiveOr(opts.loadKnM2 ?? 6.5, 6.5), q = positiveOr(opts.forceDensity ?? 16, 16);
  const oc = clampFinite(opts.oculusRatio ?? 0.18, 0, 0.6, 0.18);
  const solved = computeThrustNetworkVault({ spanX: sx, spanY: sy, nx, ny, loadKnM2: w, forceDensity: q });
  const h = solved.heightsM, crown = Math.max(0.5, solved.crownHeightM);
  const dx = sx / nx, dy = sy / ny;
  const id = (i: number, j: number): number => j * (nx + 1) + i;
  const rx = (sx * oc) / 2, ry = (sy * oc) / 2;
  const shell: TriMeshData[] = [], heat = emptyMeshData("Vault Thrust Heatmap");
  let volume = 0;
  for (let j = 0; j < ny; j += 1) for (let i = 0; i < nx; i += 1) {
    const x0 = -sx / 2 + i * dx, y0 = -sy / 2 + j * dy;
    const qd: Pt[] = [[x0, y0, h[id(i, j)]], [x0 + dx, y0, h[id(i + 1, j)]],
      [x0 + dx, y0 + dy, h[id(i + 1, j + 1)]], [x0, y0 + dy, h[id(i, j + 1)]]];
    const cx = x0 + dx / 2, cy = y0 + dy / 2;
    const hasOculus = oc > 0 && rx > 0 && ry > 0;
    if (hasOculus && (cx / rx) ** 2 + (cy / ry) ** 2 < 1) continue;
    const zc = (qd[0][2] + qd[1][2] + qd[2][2] + qd[3][2]) / 4;
    const t = 0.08 + 0.1 * (1 - zc / crown);
    const up = qd.map((p): Pt => [p[0], p[1], p[2] + t / 2]), dn = qd.map((p): Pt => [p[0], p[1], p[2] - t / 2]);
    const piece = emptyMeshData("Shell");
    pushQuad(piece, up[0], up[1], up[2], up[3], [214, 208, 197]);
    pushQuad(piece, dn[3], dn[2], dn[1], dn[0], [186, 180, 170]);
    shell.push(piece);
    volume += dx * dy * t;
    const hz = t / 2 + 0.1;
    pushQuad(heat, [qd[0][0], qd[0][1], qd[0][2] + hz], [qd[1][0], qd[1][1], qd[1][2] + hz],
      [qd[2][0], qd[2][1], qd[2][2] + hz], [qd[3][0], qd[3][1], qd[3][2] + hz], colormapTurbo(1 - zc / crown));
  }
  const buttressH = Math.max(1.5, crown * 0.6);
  for (const gx of [-1, 1]) for (const gy of [-1, 1]) {
    shell.push(makeBox(1.4, 1.4, buttressH, { x: (gx * sx) / 2, y: (gy * sy) / 2, z: buttressH / 2 }));
  }
  const edges: [number, number][][] = [
    Array.from({ length: nx + 1 }, (_, i) => [i, 0] as [number, number]),
    Array.from({ length: nx + 1 }, (_, i) => [i, ny] as [number, number]),
    Array.from({ length: ny + 1 }, (_, j) => [0, j] as [number, number]),
    Array.from({ length: ny + 1 }, (_, j) => [nx, j] as [number, number]),
  ];
  const ribCurves = edges.map((edge) => curve("Rib", edge.map(([i, j]): Vec3 => ({ x: -sx / 2 + i * dx, y: -sy / 2 + j * dy, z: h[id(i, j)] }))));
  const ribMesh = emptyMeshData("Ribs");
  for (const edge of edges) for (let k = 1; k < edge.length; k += 1) {
    const [i0, j0] = edge[k - 1], [i1, j1] = edge[k];
    pushPrism(ribMesh, [-sx / 2 + i0 * dx, -sy / 2 + j0 * dy, h[id(i0, j0)]], [-sx / 2 + i1 * dx, -sy / 2 + j1 * dy, h[id(i1, j1)]], 0.12, [178, 168, 152]);
  }
  heat.heatmapMeta = heatMeta("Vault Thrust Compression", "kN/m", Math.max(1, solved.maxCompressionMpa * 1000), "turbo");
  return {
    mesh: mergeMeshes([...shell, ribMesh], "Funicular Vault Shell"), heatmapMesh: heat, ribCurves,
    crownHeightM: crown, horizontalThrustKn: solved.horizontalThrustKn,
    embodiedCarbonKg: volume * 2400 * 0.12, shellVolumeM3: volume,
  };
}

/* ── timber gridshell ───────────────────────────────────────────────── */
export interface TimberGridshellOptions { spanX?: number; spanY?: number; rise?: number; gridU?: number; gridV?: number; sectionM?: number }
export interface TimberGridshellResult {
  mesh: TriMeshData; heatmapMesh: TriMeshData; lamellaCurves: CurveData[];
  maxDeflectionMm: number; timberVolumeM3: number; embodiedCarbonKg: number;
}

export function generateTimberGridshell(opts: TimberGridshellOptions = {}): TimberGridshellResult {
  const sx = positiveOr(opts.spanX ?? 32, 32), sy = positiveOr(opts.spanY ?? 22, 22), rise = positiveOr(opts.rise ?? 6.5, 6.5);
  const nu = clampInt(opts.gridU ?? 10, 4, 20), nv = clampInt(opts.gridV ?? 8, 3, 16), sec = positiveOr(opts.sectionM ?? 0.24, 0.24);
  const surf = (u: number, v: number): Pt =>
    [(u - 0.5) * sx, (v - 0.5) * sy, rise * (1 - (2 * u - 1) ** 2) * (1 - (2 * v - 1) ** 2)];
  const eMod = 13e6, inertia = sec ** 4 / 12, sectionMod = sec ** 3 / 6;
  const beams: TriMeshData[] = [], heat = emptyMeshData("Timber Gridshell Heatmap"), lamellaCurves: CurveData[] = [];
  let timberVolume = 0, maxDeflectionMm = 0;
  const beam = (a: Pt, b: Pt, tributary: number): void => {
    const len = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]) || 0.1;
    const lineLoad = 2 * tributary;
    const util = clamp(((lineLoad * len * len) / 8) / (sectionMod * 28e3), 0, 1);
    const solid = emptyMeshData("Glulam Beam");
    pushPrism(solid, a, b, sec / 2, [150, 112, 68]);
    beams.push(solid);
    pushPrism(heat, a, b, sec / 2 + 0.02, colormapViridis(util));
    timberVolume += len * sec * sec;
    maxDeflectionMm = Math.max(maxDeflectionMm, ((5 * lineLoad * len ** 4) / (384 * eMod * inertia)) * 1000);
  };
  for (let j = 0; j <= nv; j += 1) {
    const v = j / nv;
    lamellaCurves.push(curve(`U${j}`, Array.from({ length: nu + 1 }, (_, i) => toVec(surf(i / nu, v)))));
    for (let i = 1; i <= nu; i += 1) beam(surf((i - 1) / nu, v), surf(i / nu, v), sy / (nv + 1));
  }
  for (let i = 0; i <= nu; i += 1) for (let j = 1; j <= nv; j += 1) beam(surf(i / nu, (j - 1) / nv), surf(i / nu, j / nv), sx / (nu + 1));
  for (let j = 0; j < nv; j += 1) for (let i = 0; i < nu; i += 1) {
    beam(surf(i / nu, j / nv), surf((i + 1) / nu, (j + 1) / nv), Math.min(sx / nu, sy / nv));
  }
  for (const [u0, v0, u1, v1] of [[0, 0, 1, 1], [1, 0, 0, 1]] as const) {
    lamellaCurves.push(curve("Diagonal", Array.from({ length: nu + 1 }, (_, k) => toVec(surf(u0 + ((u1 - u0) * k) / nu, v0 + ((v1 - v0) * k) / nu)))));
  }
  for (const gx of [-1, 1]) for (const gy of [-1, 1]) beams.push(makeBox(0.6, 0.6, 1, { x: (gx * sx) / 2, y: (gy * sy) / 2, z: 0.25 }));
  heat.heatmapMeta = heatMeta("Timber Gridshell Utilization", "%", 100, "viridis");
  return {
    mesh: mergeMeshes(beams, "Timber Gridshell"), heatmapMesh: heat, lamellaCurves, maxDeflectionMm,
    timberVolumeM3: timberVolume, embodiedCarbonKg: timberVolume * 480 * 0.31,
  };
}

/* ── SIMP topology optimisation ─────────────────────────────────────── */
export interface TopoOptOptions { length?: number; height?: number; thickness?: number; nx?: number; ny?: number; volumeFraction?: number }
export interface TopoOptResult {
  mesh: TriMeshData; heatmapMesh: TriMeshData; complianceRatio: number;
  achievedVolumeFraction: number; massReductionPct: number;
}

export function generateTopoOptCantilever(opts: TopoOptOptions = {}): TopoOptResult {
  const length = positiveOr(opts.length ?? 18, 18), height = positiveOr(opts.height ?? 6, 6), thick = positiveOr(opts.thickness ?? 1.2, 1.2);
  const nx = clampInt(opts.nx ?? 18, 4, 24), ny = clampInt(opts.ny ?? 6, 3, 12);
  const volFrac = clampFinite(opts.volumeFraction ?? 0.45, 0.1, 0.9, 0.45);
  const ex = length / nx, ey = height / ny, nEl = nx * ny, nDof = 2 * (nx + 1) * (ny + 1);
  const nu = 0.3, dFac = 1 / (1 - nu * nu);
  const D = [dFac, dFac * nu, 0, dFac * nu, dFac, 0, 0, 0, (dFac * (1 - nu)) / 2];
  const B = new Float64Array(24);
  const dNdx = [-0.5 / ex, 0.5 / ex, 0.5 / ex, -0.5 / ex], dNdy = [-0.5 / ey, -0.5 / ey, 0.5 / ey, 0.5 / ey];
  for (let k = 0; k < 4; k += 1) {
    B[2 * k] = dNdx[k]; B[8 + 2 * k + 1] = dNdy[k]; B[16 + 2 * k] = dNdy[k]; B[16 + 2 * k + 1] = dNdx[k];
  }
  const ke = new Float64Array(64);
  for (let r = 0; r < 8; r += 1) for (let c = 0; c < 8; c += 1) {
    let s = 0;
    for (let a = 0; a < 3; a += 1) for (let b = 0; b < 3; b += 1) s += B[a * 8 + r] * D[a * 3 + b] * B[b * 8 + c];
    ke[r * 8 + c] = s * ex * ey;
  }
  const edof = (e: number): number[] => {
    const n0 = Math.floor(e / nx) * (nx + 1) + (e % nx), n2 = n0 + nx + 2;
    return [2 * n0, 2 * n0 + 1, 2 * n0 + 2, 2 * n0 + 3, 2 * n2, 2 * n2 + 1, 2 * n2 - 2, 2 * n2 - 1];
  };
  const fixed: number[] = [];
  for (let j = 0; j <= ny; j += 1) fixed.push(2 * (j * (nx + 1)), 2 * (j * (nx + 1)) + 1);
  const fBase = new Float64Array(nDof);
  for (let j = 0; j <= ny; j += 1) fBase[2 * (j * (nx + 1) + nx) + 1] -= 1 / (ny + 1);
  const rho = new Float64Array(nEl).fill(volFrac);
  const pExp = 3, eMin = 1e-6, rmin = 1.5;
  let compliance = 0, compliance0 = 0;
  for (let iter = 0; iter < 8; iter += 1) {
    const K = new Float64Array(nDof * nDof), f = new Float64Array(fBase), Ee = new Float64Array(nEl);
    for (let e = 0; e < nEl; e += 1) {
      Ee[e] = eMin + (1 - eMin) * rho[e] ** pExp;
      const dofs = edof(e);
      for (let r = 0; r < 8; r += 1) for (let c = 0; c < 8; c += 1) K[dofs[r] * nDof + dofs[c]] += Ee[e] * ke[r * 8 + c];
    }
    applyFixed(K, nDof, f, fixed);
    const u = cgSolve(nDof, denseMatvec(K, nDof), f, nDof);
    const dc = new Float64Array(nEl);
    compliance = 0;
    for (let e = 0; e < nEl; e += 1) {
      const dofs = edof(e);
      let uku = 0;
      for (let r = 0; r < 8; r += 1) for (let c = 0; c < 8; c += 1) uku += u[dofs[r]] * ke[r * 8 + c] * u[dofs[c]];
      compliance += Ee[e] * uku;
      dc[e] = -pExp * rho[e] ** (pExp - 1) * (1 - eMin) * uku;
    }
    if (iter === 0) compliance0 = compliance;
    const dcS = new Float64Array(nEl);
    for (let e = 0; e < nEl; e += 1) {
      const ei = e % nx, ej = Math.floor(e / nx);
      let num = 0, den = 0;
      for (let dj = -3; dj <= 3; dj += 1) for (let di = -3; di <= 3; di += 1) {
        const ii = ei + di, jj = ej + dj, wgt = Math.max(0, rmin - Math.hypot(di, dj));
        if (ii < 0 || jj < 0 || ii >= nx || jj >= ny || wgt <= 0) continue;
        const nb = jj * nx + ii;
        num += wgt * rho[nb] * dc[nb];
        den += wgt;
      }
      dcS[e] = num / (Math.max(1e-9, rho[e]) * den);
    }
    let l1 = 1e-9, l2 = 1e9;
    const rhoNew = new Float64Array(nEl);
    for (let bis = 0; bis < 60; bis += 1) {
      const lmid = (l1 + l2) / 2;
      let sum = 0;
      for (let e = 0; e < nEl; e += 1) {
        rhoNew[e] = clamp(rho[e] * Math.sqrt(Math.max(0, -dcS[e]) / lmid), Math.max(0, rho[e] - 0.2), Math.min(1, rho[e] + 0.2));
        sum += rhoNew[e];
      }
      if (sum > volFrac * nEl) l1 = lmid; else l2 = lmid;
    }
    rho.set(rhoNew);
  }
  let achieved = 0;
  for (const r of rho) achieved += r;
  achieved /= nEl;
  const solids: TriMeshData[] = [], heat = emptyMeshData("SIMP Density Heatmap");
  for (let e = 0; e < nEl; e += 1) {
    const i = e % nx, j = Math.floor(e / nx);
    if (rho[e] > 0.5) solids.push(makeBox(ex * 0.96, thick, ey * 0.96, { x: (i + 0.5) * ex, y: 0, z: (j + 0.5) * ey }));
    for (const yy of [thick / 2 + 0.05, -(thick / 2 + 0.05)]) {
      pushQuad(heat, [i * ex, yy, j * ey], [(i + 1) * ex, yy, j * ey],
        [(i + 1) * ex, yy, (j + 1) * ey], [i * ex, yy, (j + 1) * ey], colormapTurbo(rho[e]));
    }
  }
  heat.heatmapMeta = heatMeta("SIMP Material Density", "ρ", 1, "turbo");
  return {
    mesh: mergeMeshes(solids, "Topology Optimised Cantilever"), heatmapMesh: heat,
    complianceRatio: compliance / Math.max(1e-12, compliance0), achievedVolumeFraction: achieved,
    massReductionPct: (1 - achieved) * 100,
  };
}

/* ── plug-in descriptor ─────────────────────────────────────────────── */
export const STRUCTURAL_KARAMBA_PLUGIN_ID = "structural-karamba";
export const STRUCTURAL_KARAMBA_NODE_KINDS = [
  "math.truss_fea_3d", "math.thrust_network_vault", "math.embodied_carbon_lca",
  "solid.funicular_vault_shell", "solid.timber_gridshell", "solid.topo_opt_cantilever",
] as const;
export const STRUCTURAL_KARAMBA_COMMANDS = officialCommands.structuralKaramba;

export const structuralKarambaManifest: PluginManifest = {
  id: STRUCTURAL_KARAMBA_PLUGIN_ID,
  name: "Structural Karamba",
  version: "1.0.0",
  author: "TOMO3D",
  description: "Truss FEA, thrust-network vaults, embodied carbon LCA, funicular vault shells, timber gridshells and SIMP topology optimisation.",
  kind: "official",
  commands: [...STRUCTURAL_KARAMBA_COMMANDS],
  nodes: [...STRUCTURAL_KARAMBA_NODE_KINDS],
  citations: [
    { label: "Block, P. & Ochsendorf, J. (2007). Thrust Network Analysis: a new methodology for three-dimensional equilibrium. Journal of the IASS 48(3), 167-173." },
    { label: "Karamba3D (Preisinger, C.) — parametric structural engineering for Grasshopper.", url: "https://karamba3d.com" },
    { label: "RIBA 2030 Climate Challenge — embodied carbon targets.", url: "https://www.architecture.com/2030" },
  ],
};

export const structuralKarambaPlugin: Tomo3DPlugin = { manifest: structuralKarambaManifest, commands };
export default structuralKarambaPlugin;
