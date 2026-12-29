import { officialCommands } from "./commandNames";
import { commands } from "./commands/crowdPedsim";
/*
 * Pedestrian crowd dynamics & evacuation plugin — pure TypeScript (Wave Q-32B-Core).
 * Deterministic 1:1 port of `crates/tomo-geom/src/crowd_pedsim_v9.rs`:
 * Helbing social-force crowd simulation, Fruin LOS / NFPA 130 egress audit,
 * a vaulted transit concourse hub and a stadium vomitory egress bowl.
 * No randomness anywhere — golden-ratio / Weyl seeding only.
 */
import type { Tomo3DPlugin, PluginManifest } from "./sdk";
import type { CurveData, HeatmapMetadata, TriMeshData, Vec3 } from "../types/blueprint";
import { clampInt, emptyCurveData, emptyMeshData, finiteOr, positiveOr } from "../core/geometry/math";
import { makeBox, mergeMeshes } from "../core/geometry/meshBuilders";
import { colormapTurbo, colormapViridis } from "./structuralKarambaPlugin";

type Rgb = [number, number, number];
type Pt = [number, number, number];

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
const clamp01 = (v: number): number => clamp(finiteOr(v, 0), 0, 1);
const frac = (v: number): number => ((v % 1) + 1) % 1;
const bx = (w: number, d: number, h: number, x: number, y: number, z: number): TriMeshData =>
  makeBox(w, d, h, { x, y, z });

/** Axis-aligned box spanning x0..x1, y0..y1, z0..z1 (Rust `add_box`). */
function addBox(parts: TriMeshData[], x0: number, x1: number, y0: number, y1: number, z0: number, z1: number): void {
  parts.push(bx(x1 - x0, y1 - y0, z1 - z0, (x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2));
}

function curve(name: string, layer: string, color: Rgb, points: Vec3[], closed = false): CurveData {
  const c = emptyCurveData();
  c.name = name; c.layer = layer; c.color = [...color] as Rgb;
  c.closed = closed; c.points = points;
  return c;
}

/** Push one flat quad; when `color` is given it is pushed per-vertex (heatmap-safe). */
function pushQuad(mesh: TriMeshData, a: Pt, b: Pt, c: Pt, d: Pt, color?: Rgb): void {
  const base = mesh.positions.length;
  const u: Pt = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
  const v: Pt = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
  const nx = u[1] * v[2] - u[2] * v[1], ny = u[2] * v[0] - u[0] * v[2], nz = u[0] * v[1] - u[1] * v[0];
  const nl = Math.hypot(nx, ny, nz) || 1;
  for (const p of [a, b, c, d]) {
    mesh.positions.push([p[0], p[1], p[2]]);
    mesh.normals.push([nx / nl, ny / nl, nz / nl]);
    if (color) (mesh.vertexColors ??= []).push([color[0], color[1], color[2]]);
  }
  mesh.indices.push(base, base + 1, base + 2, base, base + 2, base + 3);
}

/** Fruin pedestrian LOS grade 1 (A) ..= 6 (F) from density in p/m2. */
function fruinGrade(densityPM2: number): number {
  const d = Number.isFinite(densityPM2) ? Math.max(0, densityPM2) : 0;
  if (d < 0.3) return 1;
  if (d < 0.43) return 2;
  if (d < 0.72) return 3;
  if (d < 1.08) return 4;
  if (d < 2.17) return 5;
  return 6;
}

/* ---------------- Helbing social-force crowd ---------------- */

interface Agent { x: number; y: number; vx: number; vy: number }

export function computeSocialForceCrowd(opts?: {
  hallW?: number; hallD?: number; agentCount?: number; exitWidth?: number; steps?: number;
}) {
  const hallW = Math.max(10, finiteOr(opts?.hallW ?? 40, 40));
  const hallD = Math.max(8, finiteOr(opts?.hallD ?? 24, 24));
  const simAgents = clampInt(opts?.agentCount ?? 60, 8, 200);
  const effectiveAgents = clampInt(opts?.agentCount ?? 60, 8, 1000);
  const exitWidth = Math.min(hallD * 0.8, Math.max(0.8, finiteOr(opts?.exitWidth ?? 4, 4)));
  const steps = clampInt(opts?.steps ?? 50, 10, 120);
  const dt = 0.25, v0 = 1.35, tau = 0.5;
  const exitHalf = exitWidth / 2, xMax = hallW / 2, yMax = hallD / 2;

  // Deterministic golden-ratio / Weyl seeding over the left 75% of the hall.
  const xLo = -hallW / 2 + 1.5;
  const xSpan = Math.max(0.1, hallW / 4 - xLo);
  const agents: Agent[] = [];
  for (let i = 0; i < simAgents; i += 1) {
    const n = i;
    const u = frac(n * 0.6180339887498949 + 0.113);
    const v = frac(n * n * 0.6180339887498949 + n * 0.7548776662466927 + 0.271);
    agents.push({ x: xLo + u * xSpan, y: -yMax + 1 + v * (hallD - 2), vx: 1, vy: 0 });
  }

  const trajectoriesPts: Vec3[][] = agents.map((a) => [{ x: a.x, y: a.y, z: 1.1 }]);
  const densityCounts = new Float64Array(96);
  const cellArea = (hallW / 12) * (hallD / 8);
  let speedSum = 0;

  for (let step = 0; step < steps; step += 1) {
    for (let i = 0; i < simAgents; i += 1) {
      const a = agents[i];
      const { x, y, vx, vy } = a;
      // Desired driving force toward the exit funnel.
      const ty = x > xMax - 8 ? clamp(y, -exitHalf, exitHalf) : y * 0.25;
      const ddx = xMax - x, ddy = ty - y;
      const dl = Math.max(1e-6, Math.hypot(ddx, ddy));
      let fx = (v0 * (ddx / dl) - vx) / tau;
      let fy = (v0 * (ddy / dl) - vy) / tau;

      // Agent-agent social repulsion: A * exp((r_ij - d) / B).
      for (let j = 0; j < simAgents; j += 1) {
        if (j === i) continue;
        const dx = x - agents[j].x, dy = y - agents[j].y;
        const d = Math.hypot(dx, dy);
        if (d > 1e-6 && d < 2.0) {
          const mag = Math.min(6, 2.1 * Math.exp((0.4 - d) / 0.3));
          fx += mag * dx / d; fy += mag * dy / d;
        } else if (d <= 1e-6) {
          if (i % 2 === 0) fx += 0.5; else fy += 0.5;
        }
      }

      // Side-wall repulsion near y = +/-hallD/2, left wall, exit jambs.
      const distY = yMax - Math.abs(y);
      if (distY < 1.5) {
        const mag = Math.min(8, 1.8 * Math.exp((0.3 - distY) / 0.3));
        fy += y >= 0 ? -mag : mag;
      }
      const distL = x + xMax;
      if (distL < 1.5) fx += Math.min(8, 1.8 * Math.exp((0.3 - distL) / 0.3));
      if (x > xMax - 2) {
        for (const jy of [exitHalf, -exitHalf]) {
          const dx = x - xMax, dy = y - jy;
          const d = Math.hypot(dx, dy);
          if (d > 1e-6 && d < 1.5) {
            const mag = Math.min(8, 2.0 * Math.exp((0.3 - d) / 0.3));
            fx += mag * dx / d; fy += mag * dy / d;
          }
        }
        if (Math.abs(y) > exitHalf) fx -= 1.5;
      }

      let nvx = vx + fx * dt, nvy = vy + fy * dt;
      const sp = Math.hypot(nvx, nvy);
      if (sp > 2.2) { nvx *= 2.2 / sp; nvy *= 2.2 / sp; }
      speedSum += Math.hypot(nvx, nvy);
      const nx = clamp(x + nvx * dt, -xMax + 0.3, xMax + 0.8);
      const ny = clamp(y + nvy * dt, -yMax + 0.3, yMax - 0.3);
      a.x = nx; a.y = ny; a.vx = nvx; a.vy = nvy;
      trajectoriesPts[i].push({ x: nx, y: ny, z: 1.1 });

      const col = clamp(Math.floor(((nx + xMax) / hallW) * 12), 0, 11);
      const row = clamp(Math.floor(((ny + yMax) / hallD) * 8), 0, 7);
      densityCounts[row * 12 + col] += 1;
    }
  }

  const meanSpeedRaw = speedSum / (steps * simAgents);
  const meanSpeedMps = Number.isFinite(meanSpeedRaw) ? clamp(meanSpeedRaw, 0, 2.2) : 0;
  const densities = new Float64Array(96);
  let peakDensity = 0;
  for (let idx = 0; idx < 96; idx += 1) {
    densities[idx] = densityCounts[idx] / steps / cellArea;
    peakDensity = Math.max(peakDensity, densities[idx]);
  }
  peakDensity = Number.isFinite(peakDensity) ? Math.max(0, peakDensity) : 0;
  const travelTime = (0.75 * hallW) / clamp(meanSpeedMps, 0.2, 2.0);
  const evacRaw = 0.6 * travelTime + effectiveAgents / (1.15 * exitWidth);
  const evacuationTimeS = Number.isFinite(evacRaw) ? Math.max(0, evacRaw) : 0;

  // Turbo density heatmap, 12 x 8 cells at z = 0.25.
  const heatmapMesh = emptyMeshData("Pedestrian Crowd Density heatmap");
  heatmapMesh.layer = "Analysis"; heatmapMesh.color = [200, 60, 30]; heatmapMesh.vertexColors = [];
  heatmapMesh.heatmapMeta = {
    title: "Pedestrian Crowd Density", unit: "p/m²", minValue: 0,
    maxValue: Math.max(peakDensity, 0.01), palette: "turbo",
  } satisfies HeatmapMetadata;
  const cw = hallW / 12, cd = hallD / 8;
  for (let row = 0; row < 8; row += 1) for (let col = 0; col < 12; col += 1) {
    const x0 = -xMax + col * cw, x1 = x0 + cw, y0 = -yMax + row * cd, y1 = y0 + cd;
    const t = peakDensity > 0 ? densities[row * 12 + col] / peakDensity : 0;
    pushQuad(heatmapMesh, [x0, y0, 0.25], [x1, y0, 0.25], [x1, y1, 0.25], [x0, y1, 0.25], colormapTurbo(t));
  }

  // 12 representative trajectories at z = 1.1 m.
  const trajectories: CurveData[] = [];
  for (let k = 0; k < 12; k += 1) {
    const idx = Math.floor(k * simAgents / 12) % simAgents;
    const pts = [...trajectoriesPts[idx]];
    if (pts.length < 2) {
      const last = pts[pts.length - 1] ?? { x: 0, y: 0, z: 1.1 };
      pts.push({ x: last.x + 0.5, y: last.y, z: 1.1 });
    }
    trajectories.push(curve("CrowdTrajectory", "Crowd PedSim", [220, 38, 38], pts));
  }

  return {
    peakDensityPM2: peakDensity, meanSpeedMps, evacuationTimeS,
    fruinLosGrade: fruinGrade(peakDensity), heatmapMesh, trajectories,
  };
}

/* ---------------- Fruin LOS / NFPA 130 audit ---------------- */

export function computeFruinLosAudit(opts?: {
  occupants?: number; corridorWidthM?: number; exitCount?: number;
  exitWidthM?: number; concourseAreaM2?: number;
}) {
  const occupants = Math.max(0, Math.trunc(finiteOr(opts?.occupants ?? 1800, 1800)));
  const corridor = Math.max(0, finiteOr(opts?.corridorWidthM ?? 6, 6));
  const exitCount = Math.max(0, Math.trunc(finiteOr(opts?.exitCount ?? 4, 4)));
  const exitW = Math.max(0, finiteOr(opts?.exitWidthM ?? 2.2, 2.2));
  const area = Math.max(1, finiteOr(opts?.concourseAreaM2 ?? 2400, 2400));
  const densityPM2 = occupants / area;
  const wEff = Math.max(1.0, Math.min(corridor * 1.5, exitCount * exitW));
  const specificFlowPMMin = 82.0 * clamp(1.0 - 0.18 * densityPM2, 0.25, 1.0);
  const clearanceRaw = occupants / (wEff * specificFlowPMMin) + 0.5;
  const clearanceTimeMin = Number.isFinite(clearanceRaw) ? Math.max(0, clearanceRaw) : 0;
  return {
    densityPM2, specificFlowPMMin, clearanceTimeMin,
    fruinLosCode: fruinGrade(densityPM2),
    nfpa130Compliant: clearanceTimeMin <= 4.0 ? 1 : 0,
  };
}

/* ---------------- transit concourse hub ---------------- */

export function generateTransitConcourseHub(opts?: {
  length?: number; width?: number; height?: number; gateCount?: number; agentCount?: number;
}) {
  const length = clamp(finiteOr(opts?.length ?? 64, 64), 12, 300);
  const width = clamp(finiteOr(opts?.width ?? 32, 32), 8, 200);
  const height = clamp(finiteOr(opts?.height ?? 12, 12), 3, 40);
  const gateCount = clampInt(opts?.gateCount ?? 6, 1, 12);
  const agentCount = clampInt(opts?.agentCount ?? 72, 8, 200);
  const x0 = -length / 2, x1 = length / 2, y0 = -width / 2, y1 = width / 2;

  const parts: TriMeshData[] = [];
  addBox(parts, x0, x1, y0, y1, -0.4, 0); // floor slab strictly at z in [-0.4, 0]
  for (const wy of [y0 - 0.3, y1]) {
    addBox(parts, x0, x1, wy, wy + 0.3, 0, height * 0.55);
    addBox(parts, x0, x1, wy, wy + 0.3, height * 0.55, height * 0.68);
  }
  addBox(parts, x0 - 0.3, x0, y0, y1, 0, height * 0.7); // west end wall
  addBox(parts, x1, x1 + 0.3, y0, y1, height * 0.62, height); // east lintel over gates

  for (let r = 0; r < 9; r += 1) { // vaulted roof ribs
    const cx = x0 + (r + 0.5) * length / 9;
    addBox(parts, cx - 0.3, cx + 0.3, y0, y1, height - 0.3, height);
  }
  const strips = 7;
  for (let s = 0; s < strips; s += 1) { // side eave strips only — wide glazed central skylight opening
    if (s !== 0 && s !== strips - 1) continue;
    const sy0 = y0 + s * width / strips, sy1 = sy0 + width / strips, ym = (sy0 + sy1) / 2;
    const zc = height + 0.4 * Math.max(0, 1 - (ym / (width / 2)) ** 2);
    addBox(parts, x0, x1, sy0, sy1, zc, zc + 0.18);
  }
  for (const [cx, cy] of [[-length * 0.25, -width * 0.22], [-length * 0.05, width * 0.22],
    [length * 0.15, -width * 0.22], [length * 0.3, width * 0.18]] as const) { // ticketing kiosks
    addBox(parts, cx - 1.4, cx + 1.4, cy - 0.9, cy + 0.9, 0, 2.6);
    addBox(parts, cx - 1.6, cx + 1.6, cy - 1.1, cy + 1.1, 2.6, 2.85);
  }
  for (const [cx, cy] of [[-length * 0.12, 0], [length * 0.08, -width * 0.08]] as const) { // escalator piers
    for (let s = 0; s < 3; s += 1) {
      const sx0 = cx - 2 + s * 1.4;
      addBox(parts, sx0, sx0 + 1.4, cy - 0.6, cy + 0.6, 0, 1 + s * 1.1);
    }
  }
  const gateW = clamp(width / gateCount * 0.55, 0.8, 3.0);
  for (let g = 0; g < gateCount; g += 1) { // east gate portals
    const gy = y0 + (g + 0.5) * width / gateCount;
    addBox(parts, x1 - 0.2, x1 + 0.2, gy - gateW / 2 - 0.25, gy - gateW / 2, 0, 3.0);
    addBox(parts, x1 - 0.2, x1 + 0.2, gy + gateW / 2, gy + gateW / 2 + 0.25, 0, 3.0);
    addBox(parts, x1 - 0.2, x1 + 0.2, gy - gateW / 2, gy + gateW / 2, 3.0, 3.5);
  }

  const mesh = mergeMeshes(parts, "TransitConcourseHub");
  mesh.layer = "Crowd PedSim"; mesh.color = [120, 140, 160];
  const exitWidth = clamp(gateCount * 1.6, 1.2, width * 0.8);
  const crowd = computeSocialForceCrowd({ hallW: length, hallD: width, agentCount, exitWidth, steps: 50 });
  // Bright cyan/white evacuation trajectories at z = 1.1 m pop against the Turbo floor heatmap.
  const trajectories = crowd.trajectories.map((t) => ({ ...t, color: [56, 224, 255] as Rgb }));
  return {
    mesh, heatmapMesh: crowd.heatmapMesh, trajectories,
    peakDensityPM2: crowd.peakDensityPM2, evacuationTimeS: crowd.evacuationTimeS,
    fruinLosGrade: crowd.fruinLosGrade,
  };
}

/* ---------------- stadium vomitory bowl ---------------- */

const polar = (r: number, a: number, z: number): Pt => [r * Math.cos(a), r * Math.sin(a), z];

export function generateStadiumVomitoryBowl(opts?: {
  outerRadius?: number; innerRadius?: number; tiers?: number; vomitories?: number; occupants?: number;
}) {
  const outer = Math.max(10, positiveOr(opts?.outerRadius ?? 48, 48));
  let inner = finiteOr(opts?.innerRadius ?? 24, 24);
  if (inner <= 0 || inner >= outer) inner = outer * 0.35;
  const tiers = clampInt(opts?.tiers ?? 10, 2, 16);
  const vomitories = clampInt(opts?.vomitories ?? 8, 1, 24);
  const occupants = Math.max(0, Math.trunc(finiteOr(opts?.occupants ?? 6000, 6000)));
  const tierH = 1.0;
  const treadZ = (radius: number): number => {
    const t = Math.floor((radius - inner) / (outer - inner) * tiers);
    return (clamp(t, 0, tiers - 1) + 1) * tierH;
  };

  const bowl = emptyMeshData("StadiumVomitoryBowl");
  const parts: TriMeshData[] = [];
  addBox(parts, -inner, inner, -inner * 0.75, inner * 0.75, -0.3, 0); // pitch slab at z <= 0
  const seg = 64;
  const ringQuad = (mesh: TriMeshData, r: number, a0: number, a1: number, za: number, zb: number, r2: number): void => {
    pushQuad(mesh, polar(r, a0, za), polar(r2, a0, zb), polar(r2, a1, zb), polar(r, a1, za));
  };
  for (let i = 0; i < seg; i += 1) { // outer base ring band at z <= 0
    const a0 = 2 * Math.PI * i / seg, a1 = 2 * Math.PI * (i + 1) / seg;
    ringQuad(bowl, outer, a0, a1, -2.0, 0.0, outer);
  }
  for (let t = 0; t < tiers; t += 1) { // tiered seating risers & treads
    const r0 = inner + (outer - inner) * t / tiers;
    const r1 = inner + (outer - inner) * (t + 1) / tiers;
    for (let i = 0; i < seg; i += 1) {
      const a0 = 2 * Math.PI * i / seg, a1 = 2 * Math.PI * (i + 1) / seg;
      ringQuad(bowl, r0, a0, a1, (t + 1) * tierH, (t + 1) * tierH, r1); // tread
      ringQuad(bowl, r0, a0, a1, t * tierH, (t + 1) * tierH, r0); // riser
    }
  }
  const portalR = inner + (outer - inner) * 0.55;
  const portalBaseZ = treadZ(portalR);
  for (let v = 0; v < vomitories; v += 1) { // vomitory portal frames
    const a = 2 * Math.PI * v / vomitories;
    const cx = portalR * Math.cos(a), cy = portalR * Math.sin(a);
    addBox(parts, cx - 1.2, cx + 1.2, cy - 1.2, cy + 1.2, portalBaseZ, portalBaseZ + 2.4);
    addBox(parts, cx - 1.5, cx + 1.5, cy - 1.5, cy + 1.5, portalBaseZ + 2.4, portalBaseZ + 2.75);
  }
  const mesh = mergeMeshes([bowl, ...parts], "StadiumVomitoryBowl");
  mesh.layer = "Crowd PedSim"; mesh.color = [150, 160, 175];

  const annulusArea = Math.PI * (outer * outer - inner * inner);
  const audit = computeFruinLosAudit({
    occupants, corridorWidthM: vomitories * 2.4, exitCount: vomitories,
    exitWidthM: 2.4, concourseAreaM2: Math.max(1, annulusArea),
  });
  const clearanceS = Math.max(1, audit.clearanceTimeMin * 60);

  // Viridis clearance heatmap 0.25 m above the tiers.
  const heatmapMesh = emptyMeshData("Vomitory Egress Clearance heatmap");
  heatmapMesh.layer = "Analysis"; heatmapMesh.color = [60, 140, 120]; heatmapMesh.vertexColors = [];
  heatmapMesh.heatmapMeta = {
    title: "Stadium Egress Clearance", unit: "s", minValue: 0, maxValue: clearanceS, palette: "viridis",
  } satisfies HeatmapMetadata;
  const halfGap = Math.PI / vomitories;
  for (let t = 0; t < tiers; t += 1) {
    const r0 = inner + (outer - inner) * t / tiers;
    const r1 = inner + (outer - inner) * (t + 1) / tiers;
    const z = (t + 1) * tierH + 0.25;
    for (let i = 0; i < seg; i += 1) {
      const a0 = 2 * Math.PI * i / seg, a1 = 2 * Math.PI * (i + 1) / seg, am = (a0 + a1) / 2;
      const rel = frac(am * vomitories / (2 * Math.PI));
      const fracT = halfGap > 0 ? Math.min(rel * 2 * Math.PI / vomitories, halfGap) / halfGap : 0;
      const valueS = clearanceS * (0.5 + 0.5 * fracT);
      pushQuad(heatmapMesh, polar(r0, a0, z), polar(r1, a0, z), polar(r1, a1, z), polar(r0, a1, z),
        colormapViridis(clamp01(valueS / clearanceS)));
    }
  }

  // Radial flow paths converging from between vomitories onto each portal.
  const flowPaths: CurveData[] = [];
  for (let v = 0; v < vomitories; v += 1) {
    const aVom = 2 * Math.PI * v / vomitories;
    const pts: Vec3[] = [];
    for (let s = 0; s <= 5; s += 1) {
      const f = s / 5;
      const radius = outer * 0.96 + (inner + 1 - outer * 0.96) * f;
      const ang = aVom + halfGap * (1 - f);
      const p = polar(radius, ang, treadZ(radius) + 1.0);
      pts.push({ x: p[0], y: p[1], z: p[2] });
    }
    flowPaths.push(curve("VomitoryFlowPath", "Crowd PedSim", [34, 197, 94], pts));
  }

  return {
    mesh, heatmapMesh, flowPaths,
    clearanceTimeMin: audit.clearanceTimeMin, peakDensityPM2: audit.densityPM2,
    seatCount: Math.max(0, Math.trunc(annulusArea / 0.55 * 0.85)),
  };
}

/* ---------------- plug-in descriptor ---------------- */

export const CROWD_PEDSIM_PLUGIN_ID = "crowd-pedsim";
export const CROWD_PEDSIM_NODE_KINDS = ["math.social_force_crowd", "math.fruin_los_audit", "solid.transit_concourse_hub", "solid.stadium_vomitory_bowl"] as const;
export const CROWD_PEDSIM_COMMANDS = officialCommands.crowdPedsim;

export const crowdPedsimManifest: PluginManifest = {
  id: CROWD_PEDSIM_PLUGIN_ID,
  name: "Pedestrian Crowd Dynamics & Evacuation (Helbing / Fruin / NFPA 130)",
  version: "1.0.0",
  author: "TOMO3D Research",
  description: "Deterministic Helbing social-force crowd simulation with Fruin LOS grading, NFPA 130 / SFPE egress audits, transit concourse hubs and stadium vomitory egress bowls.",
  kind: "official",
  commands: [...CROWD_PEDSIM_COMMANDS],
  nodes: [...CROWD_PEDSIM_NODE_KINDS],
  citations: [
    { label: "Helbing, D. & Molnár, P. (1995). Social force model for pedestrian dynamics. Physical Review E, 51(5), 4282–4286." },
    { label: "Fruin, J. J. (1971). Pedestrian Planning and Design. Metropolitan Association of Urban Designers and Environmental Planners." },
    { label: "NFPA 130, Standard for Fixed Guideway Transit and Passenger Rail Systems; SFPE Handbook of Fire Protection Engineering (egress hydraulics)." },
  ],
};

export const crowdPedsimPlugin: Tomo3DPlugin = { manifest: crowdPedsimManifest, commands };
export default crowdPedsimPlugin;
