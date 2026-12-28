/*
 * Wave R6-4c: analysis display shaders, analysis overlays and local mesh
 * editing for the browser-preview fallback.
 *
 * - Zebra / EMap / DraftAngle are real GLSL ShaderMaterials (reflection
 *   stripes, sphere-map environment reflection, draft-angle colour ramp).
 * - CurvatureGraph / Dir / ShowEdges build Three.js overlay geometry
 *   (comb hairlines, normal arrows, magenta naked-edge segments).
 * - Weld / Unweld / ReduceMesh / FillMeshHoles / RepairMesh mirror the Rust
 *   kernels in `crates/tomo-geom/src/mesh_ops_r6.rs` so the browser
 *   preview behaves like the Tauri desktop app. Connectivity is derived
 *   from spatially coincident vertices (1e-4), matching the kernel.
 */
import * as THREE from "three";
import type { DisplayMode, TriMeshData } from "../types/blueprint";
import { meshTriangles } from "../core/geometry/meshBufferIo";

type Pt = [number, number, number];

const SPATIAL_EPSILON = 1e-4;
const AREA_EPSILON = 1e-12;

/* ===================================================================== */
/* Small vector helpers                                                    */
/* ===================================================================== */

function clamp01(value: number): number {
  return Math.min(1, Math.max(0, value));
}

function ptAdd(a: Pt, b: Pt): Pt {
  return [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
}

function ptSub(a: Pt, b: Pt): Pt {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}

function ptScale(a: Pt, s: number): Pt {
  return [a[0] * s, a[1] * s, a[2] * s];
}

function ptCross(a: Pt, b: Pt): Pt {
  return [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ];
}

function ptLength(a: Pt): number {
  return Math.hypot(a[0], a[1], a[2]);
}

function ptDistance(a: Pt, b: Pt): number {
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}

function ptNormalize(a: Pt, fallback: Pt = [0, 0, 1]): Pt {
  const len = ptLength(a);
  if (!Number.isFinite(len) || len < 1e-12) return [...fallback] as Pt;
  return [a[0] / len, a[1] / len, a[2] / len];
}

function sanitizeTolerance(tolerance: number): number {
  return Number.isFinite(tolerance) && tolerance > 0 ? tolerance : SPATIAL_EPSILON;
}

function quantKey(point: readonly number[], tolerance: number): string {
  return `${Math.round(point[0] / tolerance)},${Math.round(point[1] / tolerance)},${Math.round(point[2] / tolerance)}`;
}

function triangleIndices(mesh: TriMeshData): [number, number, number][] {
  return meshTriangles(mesh);
}

/* ===================================================================== */
/* Shader materials: Zebra / EMap / DraftAngle                            */
/* ===================================================================== */

export type AnalysisShaderMode = "zebra" | "emap" | "draftangle";

const ANALYSIS_SHADER_MODES: ReadonlySet<DisplayMode> = new Set<DisplayMode>([
  "zebra",
  "emap",
  "draftangle",
]);

export function isAnalysisShaderMode(mode: DisplayMode): mode is AnalysisShaderMode {
  return ANALYSIS_SHADER_MODES.has(mode);
}

export interface AnalysisShaderOptions {
  /** Zebra stripe count around the reflection sphere. */
  zebraFrequency?: number;
  zebraColorA?: number;
  zebraColorB?: number;
  /** EMap longitude/latitude checker density. */
  emapGrid?: number;
  /** Draft pull direction (defaults to world +Z). */
  draftDirection?: Pt;
  draftMinAngle?: number;
  draftMaxAngle?: number;
}

/*
 * World-space vertex stage shared by the analysis shaders. The view
 * direction is interpolated from the vertex stage so the fragment stage
 * never needs the cameraPosition uniform.
 */
const ANALYSIS_VERTEX_SHADER = /* glsl */ `
  #include <clipping_planes_pars_vertex>
  varying vec3 vWorldPosition;
  varying vec3 vWorldNormal;
  varying vec3 vViewDir;

  void main() {
    vec4 worldPosition = modelMatrix * vec4(position, 1.0);
    vWorldPosition = worldPosition.xyz;
    vWorldNormal = normalize(mat3(modelMatrix) * normal);
    vViewDir = isOrthographic
      ? vec3(viewMatrix[0][2], viewMatrix[1][2], viewMatrix[2][2])
      : normalize(cameraPosition - worldPosition.xyz);
    vec4 mvPosition = viewMatrix * worldPosition;
    gl_Position = projectionMatrix * mvPosition;
    #include <clipping_planes_vertex>
  }
`;

const ZEBRA_FRAGMENT_SHADER = /* glsl */ `
  #include <clipping_planes_pars_fragment>
  uniform float uFrequency;
  uniform vec3 uColorA;
  uniform vec3 uColorB;
  varying vec3 vWorldNormal;
  varying vec3 vViewDir;

  void main() {
    #include <clipping_planes_fragment>
    vec3 normal = normalize(vWorldNormal);
    vec3 viewDir = normalize(vViewDir);
    vec3 reflected = reflect(-viewDir, normal);
    float band = asin(clamp(reflected.y, -1.0, 1.0)) * uFrequency;
    float stripe = smoothstep(-0.05, 0.05, sin(band));
    vec3 color = mix(uColorA, uColorB, stripe);
    gl_FragColor = vec4(color, 1.0);
  }
`;

const EMAP_FRAGMENT_SHADER = /* glsl */ `
  uniform float uGrid;
  varying vec3 vWorldNormal;
  varying vec3 vViewDir;

  void main() {
    vec3 normal = normalize(vWorldNormal);
    vec3 viewDir = normalize(vViewDir);
    vec3 reflected = normalize(reflect(-viewDir, normal));
    float longitude = atan(reflected.z, reflected.x) / 6.28318530718 + 0.5;
    float latitude = asin(clamp(reflected.y, -1.0, 1.0)) / 3.14159265359 + 0.5;
    vec3 sky = mix(vec3(0.04, 0.09, 0.20), vec3(0.55, 0.75, 1.0), latitude);
    vec3 ground = mix(vec3(0.12, 0.07, 0.03), vec3(0.55, 0.42, 0.25), latitude);
    vec3 environment = mix(ground, sky, smoothstep(0.45, 0.55, latitude));
    float checker = mod(floor(longitude * uGrid) + floor(latitude * uGrid * 0.5), 2.0);
    environment = mix(environment, environment * 1.25 + 0.04, checker * 0.35);
    gl_FragColor = vec4(environment, 1.0);
  }
`;

const DRAFT_ANGLE_FRAGMENT_SHADER = /* glsl */ `
  uniform vec3 uDirection;
  uniform float uMinAngle;
  uniform float uMaxAngle;
  varying vec3 vWorldPosition;

  vec3 ramp(float t) {
    vec3 c0 = vec3(0.05, 0.15, 0.65);
    vec3 c1 = vec3(0.00, 0.75, 0.90);
    vec3 c2 = vec3(0.20, 0.85, 0.25);
    vec3 c3 = vec3(1.00, 0.85, 0.10);
    vec3 c4 = vec3(0.95, 0.12, 0.08);
    float s = clamp(t, 0.0, 1.0) * 4.0;
    if (s < 1.0) return mix(c0, c1, s);
    if (s < 2.0) return mix(c1, c2, s - 1.0);
    if (s < 3.0) return mix(c2, c3, s - 2.0);
    return mix(c3, c4, s - 3.0);
  }

  void main() {
    /* Flat face normal from screen-space derivatives: draft is a face
       property, so smooth vertex normals would blur the ramp. */
    vec3 faceNormal = normalize(cross(dFdx(vWorldPosition), dFdy(vWorldPosition)));
    vec3 direction = normalize(uDirection);
    /* Draft angle: 0 = wall parallel to the pull direction, 90 = facing
       the pull direction, negative = undercut. */
    float angle = degrees(asin(clamp(dot(faceNormal, direction), -1.0, 1.0)));
    float span = max(uMaxAngle - uMinAngle, 0.0001);
    gl_FragColor = vec4(ramp((angle - uMinAngle) / span), 1.0);
  }
`;

export function createAnalysisMaterial(
  mode: AnalysisShaderMode,
  options: AnalysisShaderOptions = {},
): THREE.ShaderMaterial {
  const shared = {
    side: THREE.DoubleSide,
    transparent: false,
    depthWrite: true,
    vertexShader: ANALYSIS_VERTEX_SHADER,
  };
  switch (mode) {
    case "zebra":
      return new THREE.ShaderMaterial({
        ...shared,
        name: "ZebraAnalysis",
        clipping: true,
        uniforms: {
          uFrequency: { value: options.zebraFrequency ?? 18 },
          uColorA: { value: new THREE.Color(options.zebraColorA ?? 0x101418) },
          uColorB: { value: new THREE.Color(options.zebraColorB ?? 0xf5f7fa) },
        },
        fragmentShader: ZEBRA_FRAGMENT_SHADER,
      });
    case "emap":
      return new THREE.ShaderMaterial({
        ...shared,
        name: "EMapAnalysis",
        uniforms: {
          uGrid: { value: options.emapGrid ?? 24 },
        },
        fragmentShader: EMAP_FRAGMENT_SHADER,
      });
    case "draftangle":
      return new THREE.ShaderMaterial({
        ...shared,
        name: "DraftAngleAnalysis",
        uniforms: {
          uDirection: { value: new THREE.Vector3(...(options.draftDirection ?? [0, 0, 1])) },
          uMinAngle: { value: options.draftMinAngle ?? -10 },
          uMaxAngle: { value: options.draftMaxAngle ?? 10 },
        },
        fragmentShader: DRAFT_ANGLE_FRAGMENT_SHADER,
      });
  }
}

/* ===================================================================== */
/* Analysis overlays: naked edges / curvature graph / Dir arrows          */
/* ===================================================================== */

export interface AnalysisOverlayState {
  curvatureGraph: boolean;
  dir: boolean;
  dirFlip: boolean;
  nakedEdges: boolean;
}

export const DEFAULT_ANALYSIS_OVERLAYS: AnalysisOverlayState = {
  curvatureGraph: false,
  dir: false,
  dirFlip: false,
  nakedEdges: false,
};

export interface CurvatureGraphOptions {
  /** Multiplier on the comb hairline length. */
  scale?: number;
  /** Maximum number of hairlines drawn per mesh. */
  maxLines?: number;
}

export interface DirOverlayOptions {
  /** Reverse every arrow (Dir Flip toggle). */
  flip?: boolean;
  /** Maximum number of face arrows drawn per mesh. */
  maxArrows?: number;
}

export interface NakedEdgeOptions {
  color?: number;
}

/** Boundary segments used by exactly one triangle, in first-seen order. */
export function nakedEdgeSegments(mesh: TriMeshData): Array<[Pt, Pt]> {
  const order: string[] = [];
  const counts = new Map<string, number>();
  const representative = new Map<string, [Pt, Pt]>();

  for (const tri of triangleIndices(mesh)) {
    const points: Pt[] = [];
    let valid = true;
    for (const index of tri) {
      const point = mesh.positions[index];
      if (!point) {
        valid = false;
        break;
      }
      points.push([point[0], point[1], point[2]]);
    }
    if (!valid) continue;
    const keys = points.map((point) => quantKey(point, SPATIAL_EPSILON));
    for (let i = 0; i < 3; i += 1) {
      const u = keys[i] as string;
      const v = keys[(i + 1) % 3] as string;
      const key = u <= v ? `${u}|${v}` : `${v}|${u}`;
      if (!counts.has(key)) {
        order.push(key);
        representative.set(key, [points[i] as Pt, points[(i + 1) % 3] as Pt]);
      }
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
  }

  return order
    .filter((key) => counts.get(key) === 1)
    .map((key) => representative.get(key) as [Pt, Pt]);
}

/** Magenta naked-edge overlay (ShowEdges). */
export function buildNakedEdgeOverlay(
  meshes: TriMeshData[],
  options: NakedEdgeOptions = {},
): THREE.Group {
  const group = new THREE.Group();
  group.name = "analysis__nakedEdges";
  const segments: number[] = [];
  for (const mesh of meshes) {
    for (const [a, b] of nakedEdgeSegments(mesh)) {
      segments.push(a[0], a[1], a[2], b[0], b[1], b[2]);
    }
  }
  if (segments.length === 0) return group;
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.Float32BufferAttribute(segments, 3));
  const material = new THREE.LineBasicMaterial({
    color: options.color ?? 0xff00ff,
    transparent: true,
    opacity: 0.95,
    depthTest: false,
  });
  const lines = new THREE.LineSegments(geometry, material);
  lines.name = "analysis__nakedEdges__lines";
  lines.renderOrder = 8;
  group.add(lines);
  return group;
}

function curvatureColor(t: number): Pt {
  const c = clamp01(t);
  if (c < 0.5) {
    const k = c / 0.5;
    return [0.2 + 0.8 * k, 0.9, 0.25];
  }
  const k = (c - 0.5) / 0.5;
  return [1, 0.9 - 0.75 * k, 0.15];
}

/**
 * CurvatureGraph comb hairlines: one hair per vertex, along the vertex
 * normal, length proportional to the discrete mean-curvature magnitude
 * (Laplacian estimate normalised by the average edge length), coloured
 * green -> yellow -> red.
 */
export function buildCurvatureGraphOverlay(
  meshes: TriMeshData[],
  options: CurvatureGraphOptions = {},
): THREE.Group {
  const group = new THREE.Group();
  group.name = "analysis__curvatureGraph";
  const scale = Number.isFinite(options.scale) && (options.scale as number) > 0 ? (options.scale as number) : 1;
  const maxLines = Math.max(1, Math.round(options.maxLines ?? 20000));

  for (const mesh of meshes) {
    const triangles = triangleIndices(mesh);
    if (triangles.length === 0 || mesh.positions.length === 0) continue;
    const neighbors: Array<Set<number>> = mesh.positions.map(() => new Set<number>());
    for (const [a, b, c] of triangles) {
      const pairs: Array<[number, number]> = [[a, b], [b, c], [c, a]];
      for (const [u, v] of pairs) {
        if (u === v || u >= neighbors.length || v >= neighbors.length) continue;
        (neighbors[u] as Set<number>).add(v);
        (neighbors[v] as Set<number>).add(u);
      }
    }

    const positions: number[] = [];
    const colors: number[] = [];
    const stride = Math.max(1, Math.ceil(mesh.positions.length / maxLines));
    for (let i = 0; i < mesh.positions.length; i += stride) {
      const adjacent = neighbors[i];
      const point = mesh.positions[i];
      if (!adjacent || adjacent.size === 0 || !point) continue;
      const origin: Pt = [point[0], point[1], point[2]];
      let average: Pt = [0, 0, 0];
      let edgeSum = 0;
      adjacent.forEach((j) => {
        const other = mesh.positions[j];
        if (!other) return;
        average = ptAdd(average, [other[0], other[1], other[2]]);
        edgeSum += ptDistance(origin, [other[0], other[1], other[2]]);
      });
      const inv = 1 / adjacent.size;
      const mean: Pt = [
        average[0] * inv - origin[0],
        average[1] * inv - origin[1],
        average[2] * inv - origin[2],
      ];
      const averageEdge = Math.max(edgeSum / adjacent.size, 1e-9);
      const curvature = ptLength(mean) / averageEdge;
      const t = clamp01(curvature * 2);
      const normalRaw = mesh.normals[i];
      const direction = normalRaw
        ? ptNormalize([normalRaw[0], normalRaw[1], normalRaw[2]], ptNormalize(mean))
        : ptNormalize(mean);
      const length = averageEdge * 0.75 * (0.15 + t) * scale;
      const tip = ptAdd(origin, ptScale(direction, length));
      positions.push(origin[0], origin[1], origin[2], tip[0], tip[1], tip[2]);
      const color = curvatureColor(t);
      colors.push(color[0], color[1], color[2], color[0], color[1], color[2]);
    }

    if (positions.length === 0) continue;
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
    geometry.setAttribute("color", new THREE.Float32BufferAttribute(colors, 3));
    const material = new THREE.LineBasicMaterial({
      vertexColors: true,
      transparent: true,
      opacity: 0.95,
    });
    const lines = new THREE.LineSegments(geometry, material);
    lines.name = "analysis__curvatureGraph__lines";
    lines.renderOrder = 7;
    group.add(lines);
  }
  return group;
}

/** Dir normal arrows on face centres, flipped by the Dir Flip toggle. */
export function buildDirOverlay(
  meshes: TriMeshData[],
  options: DirOverlayOptions = {},
): THREE.Group {
  const group = new THREE.Group();
  group.name = "analysis__dir";
  const flip = options.flip ?? false;
  const maxArrows = Math.max(1, Math.round(options.maxArrows ?? 4000));
  const positions: number[] = [];

  for (const mesh of meshes) {
    const triangles = triangleIndices(mesh);
    if (triangles.length === 0) continue;
    const stride = Math.max(1, Math.ceil(triangles.length / maxArrows));
    for (let t = 0; t < triangles.length; t += stride) {
      const [a, b, c] = triangles[t] as [number, number, number];
      const pa = mesh.positions[a];
      const pb = mesh.positions[b];
      const pc = mesh.positions[c];
      if (!pa || !pb || !pc) continue;
      const va: Pt = [pa[0], pa[1], pa[2]];
      const vb: Pt = [pb[0], pb[1], pb[2]];
      const vc: Pt = [pc[0], pc[1], pc[2]];
      const face = ptCross(ptSub(vb, va), ptSub(vc, va));
      const length = ptLength(face);
      if (!(length > AREA_EPSILON)) continue;
      let normal = ptScale(face, 1 / length);
      if (flip) normal = ptScale(normal, -1);
      const centroid: Pt = [
        (va[0] + vb[0] + vc[0]) / 3,
        (va[1] + vb[1] + vc[1]) / 3,
        (va[2] + vb[2] + vc[2]) / 3,
      ];
      const edgeScale = (ptDistance(va, vb) + ptDistance(vb, vc) + ptDistance(vc, va)) / 3;
      const arrowLength = Math.max(edgeScale * 0.65, 1e-6);
      const tip = ptAdd(centroid, ptScale(normal, arrowLength));
      const sideSeed: Pt =
        Math.abs(normal[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0];
      const side = ptScale(ptNormalize(ptCross(normal, sideSeed)), arrowLength * 0.22);
      const barbBase = ptAdd(centroid, ptScale(normal, arrowLength * 0.7));
      positions.push(centroid[0], centroid[1], centroid[2], tip[0], tip[1], tip[2]);
      positions.push(tip[0], tip[1], tip[2], ...ptAdd(barbBase, side));
      positions.push(tip[0], tip[1], tip[2], ...ptSub(barbBase, side));
    }
  }

  if (positions.length === 0) return group;
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
  const material = new THREE.LineBasicMaterial({
    color: flip ? 0xff8a4c : 0x8ef7a0,
    transparent: true,
    opacity: 0.9,
  });
  const lines = new THREE.LineSegments(geometry, material);
  lines.name = "analysis__dir__lines";
  lines.renderOrder = 7;
  group.add(lines);
  return group;
}

/* ===================================================================== */
/* Local mesh editing (mirrors crates/tomo-geom/src/mesh_ops_r6.rs)  */
/* ===================================================================== */

export interface MeshEditResult {
  mesh: TriMeshData;
  summary: string;
}

interface MeshSize {
  vertices: number;
  triangles: number;
}

function meshSize(mesh: TriMeshData): MeshSize {
  return { vertices: mesh.positions.length, triangles: triangleIndices(mesh).length };
}

function cloneMesh(mesh: TriMeshData): TriMeshData {
  return {
    ...mesh,
    color: [...mesh.color] as [number, number, number],
    positions: mesh.positions.map((p) => [...p] as Pt),
    normals: mesh.normals.map((n) => [...n] as Pt),
    indices: [...mesh.indices],
    edges: mesh.edges.map((e) => [...e] as Pt),
  };
}

function emptyLike(mesh: TriMeshData): TriMeshData {
  return {
    ...mesh,
    color: [...mesh.color] as [number, number, number],
    positions: [],
    normals: [],
    indices: [],
    edges: [],
  };
}

function refreshNormals(mesh: TriMeshData): void {
  if (mesh.positions.length === 0) {
    mesh.normals = [];
    return;
  }
  const accumulated: Pt[] = mesh.positions.map(() => [0, 0, 0]);
  for (const [a, b, c] of triangleIndices(mesh)) {
    const pa = mesh.positions[a];
    const pb = mesh.positions[b];
    const pc = mesh.positions[c];
    if (!pa || !pb || !pc) continue;
    const face = ptCross(ptSub(pb, pa), ptSub(pc, pa));
    accumulated[a] = ptAdd(accumulated[a] as Pt, face);
    accumulated[b] = ptAdd(accumulated[b] as Pt, face);
    accumulated[c] = ptAdd(accumulated[c] as Pt, face);
  }
  mesh.normals = accumulated.map((n) => ptNormalize(n));
}

function ensureTriangleIndices(mesh: TriMeshData): void {
  if (mesh.indices.length > 0 || mesh.positions.length < 3) return;
  for (let i = 0; i + 2 < mesh.positions.length; i += 3) {
    mesh.indices.push(i, i + 1, i + 2);
  }
}

function summarize(
  label: string,
  before: MeshSize,
  mesh: TriMeshData,
  detail = "",
): MeshEditResult {
  const after = meshSize(mesh);
  return {
    mesh,
    summary:
      `${label}: ${before.vertices} → ${after.vertices} verts, ` +
      `${before.triangles} → ${after.triangles} tris` +
      `${detail ? ` (${detail})` : ""}.`,
  };
}

/** Merge vertices within tolerance, remap triangles and drop collapsed faces. */
export function weldMesh(mesh: TriMeshData, tolerance = SPATIAL_EPSILON): MeshEditResult {
  const before = meshSize(mesh);
  const tol = sanitizeTolerance(tolerance);
  const result = emptyLike(mesh);
  result.edges = mesh.edges.map((e) => [...e] as Pt);

  const remap: number[] = [];
  const cells = new Map<string, number>();
  for (const position of mesh.positions) {
    const key = quantKey(position, tol);
    const existing = cells.get(key);
    if (existing !== undefined) {
      remap.push(existing);
      continue;
    }
    const next = result.positions.length;
    cells.set(key, next);
    result.positions.push([position[0], position[1], position[2]]);
    remap.push(next);
  }

  for (const tri of triangleIndices(mesh)) {
    const a = remap[tri[0]];
    const b = remap[tri[1]];
    const c = remap[tri[2]];
    if (a === undefined || b === undefined || c === undefined) continue;
    if (a === b || b === c || a === c) continue;
    result.indices.push(a, b, c);
  }

  refreshNormals(result);
  return summarize("Weld", before, result, `tolerance ${tol}`);
}

/** Split every triangle into its own three vertices (flat-shaded soup). */
export function unweldMesh(mesh: TriMeshData): MeshEditResult {
  const before = meshSize(mesh);
  const result = emptyLike(mesh);
  result.edges = mesh.edges.map((e) => [...e] as Pt);
  const hasNormals = mesh.normals.length === mesh.positions.length;

  for (const tri of triangleIndices(mesh)) {
    let valid = true;
    for (const index of tri) {
      if (!mesh.positions[index]) valid = false;
    }
    if (!valid) continue;
    for (const corner of tri) {
      const index = result.positions.length;
      result.positions.push([...mesh.positions[corner]]);
      if (hasNormals) {
        const normal = mesh.normals[corner];
        if (normal) result.normals.push([...normal] as Pt);
      }
      result.indices.push(index);
    }
  }
  if (!hasNormals) refreshNormals(result);
  return summarize("Unweld", before, result);
}

function cullDegenerateFaces(mesh: TriMeshData): number {
  const kept: number[] = [];
  let removed = 0;
  for (const [a, b, c] of triangleIndices(mesh)) {
    if (a === b || b === c || a === c) {
      removed += 1;
      continue;
    }
    const pa = mesh.positions[a];
    const pb = mesh.positions[b];
    const pc = mesh.positions[c];
    if (!pa || !pb || !pc) {
      removed += 1;
      continue;
    }
    const area2 = ptLength(ptCross(ptSub(pb, pa), ptSub(pc, pa)));
    if (!(area2 > AREA_EPSILON) || !Number.isFinite(area2)) {
      removed += 1;
      continue;
    }
    kept.push(a, b, c);
  }
  mesh.indices = kept;
  return removed;
}

/** Propagate a consistent winding across triangles sharing edges. */
function unifyWinding(mesh: TriMeshData): void {
  const triangles = triangleIndices(mesh);
  if (triangles.length === 0) return;
  const edgeMap = new Map<string, Array<{ t: number; forward: boolean }>>();
  const order: string[] = [];
  triangles.forEach((tri, t) => {
    const pairs: Array<[number, number]> = [[tri[0], tri[1]], [tri[1], tri[2]], [tri[2], tri[0]]];
    for (const [u, v] of pairs) {
      const key = u <= v ? `${u}|${v}` : `${v}|${u}`;
      if (!edgeMap.has(key)) {
        edgeMap.set(key, []);
        order.push(key);
      }
      (edgeMap.get(key) as Array<{ t: number; forward: boolean }>).push({ t, forward: u <= v });
    }
  });

  const adjacency: Array<Array<{ t: number; same: boolean }>> = triangles.map(() => []);
  for (const key of order) {
    const entries = edgeMap.get(key) as Array<{ t: number; forward: boolean }>;
    if (entries.length !== 2) continue;
    const e0 = entries[0] as { t: number; forward: boolean };
    const e1 = entries[1] as { t: number; forward: boolean };
    const same = e0.forward === e1.forward;
    (adjacency[e0.t] as Array<{ t: number; same: boolean }>).push({ t: e1.t, same });
    (adjacency[e1.t] as Array<{ t: number; same: boolean }>).push({ t: e0.t, same });
  }

  const flip = triangles.map(() => false);
  const visited = triangles.map(() => false);
  for (let seed = 0; seed < triangles.length; seed += 1) {
    if (visited[seed]) continue;
    visited[seed] = true;
    const stack = [seed];
    while (stack.length > 0) {
      const t = stack.pop() as number;
      for (const neighbor of adjacency[t] as Array<{ t: number; same: boolean }>) {
        if (visited[neighbor.t]) continue;
        visited[neighbor.t] = true;
        flip[neighbor.t] = flip[t] !== neighbor.same;
        stack.push(neighbor.t);
      }
    }
  }

  triangles.forEach((tri, t) => {
    mesh.indices[t * 3] = tri[0];
    mesh.indices[t * 3 + 1] = flip[t] ? tri[2] : tri[1];
    mesh.indices[t * 3 + 2] = flip[t] ? tri[1] : tri[2];
  });
}

/** Cap closed boundary loops with a centroid fan (loops up to maxEdges). */
export function fillMeshHoles(mesh: TriMeshData, maxEdges = 1024): MeshEditResult {
  const before = meshSize(mesh);
  const result = cloneMesh(mesh);
  ensureTriangleIndices(result);
  const cap = Number.isFinite(maxEdges) ? Math.max(3, Math.floor(maxEdges)) : 1024;

  const indexOf = new Map<string, number>();
  const pointOf = new Map<string, Pt>();
  const order: Array<[string, string]> = [];
  const counts = new Map<string, number>();

  for (const tri of triangleIndices(mesh)) {
    const points: Pt[] = [];
    let valid = true;
    for (const index of tri) {
      const point = mesh.positions[index];
      if (!point) {
        valid = false;
        break;
      }
      points.push([point[0], point[1], point[2]]);
    }
    if (!valid) continue;
    const keys = points.map((point) => quantKey(point, SPATIAL_EPSILON));
    keys.forEach((key, i) => {
      if (!indexOf.has(key)) indexOf.set(key, tri[i] as number);
      if (!pointOf.has(key)) pointOf.set(key, points[i] as Pt);
    });
    for (let i = 0; i < 3; i += 1) {
      const u = keys[i] as string;
      const v = keys[(i + 1) % 3] as string;
      const key = `${u}|${v}`;
      if (!counts.has(key)) order.push([u, v]);
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
  }

  const boundary = order.filter(([u, v]) => !counts.has(`${v}|${u}`));
  const outgoing = new Map<string, string[]>();
  for (const [u, v] of boundary) {
    const list = outgoing.get(u) ?? [];
    list.push(v);
    outgoing.set(u, list);
  }

  const used = new Set<string>();
  let filled = 0;
  for (const [start, first] of boundary) {
    if (used.has(`${start}|${first}`)) continue;
    used.add(`${start}|${first}`);
    const loop: string[] = [start];
    let current = first;
    let closed = current === start;
    let guard = 0;
    while (!closed && guard <= boundary.length + 1) {
      guard += 1;
      loop.push(current);
      const next = (outgoing.get(current) ?? []).find((candidate) => !used.has(`${current}|${candidate}`));
      if (!next) break;
      used.add(`${current}|${next}`);
      current = next;
      closed = current === start;
    }
    if (!closed || loop.length < 3 || loop.length > cap) continue;
    const center: Pt = [0, 0, 0];
    for (const key of loop) {
      const point = pointOf.get(key) as Pt;
      center[0] += point[0];
      center[1] += point[1];
      center[2] += point[2];
    }
    const centerIndex = result.positions.length;
    result.positions.push([
      center[0] / loop.length,
      center[1] / loop.length,
      center[2] / loop.length,
    ]);
    for (let i = 0; i < loop.length; i += 1) {
      const u = loop[i] as string;
      const v = loop[(i + 1) % loop.length] as string;
      const iu = indexOf.get(u);
      const iv = indexOf.get(v);
      if (iu === undefined || iv === undefined) continue;
      result.indices.push(iv, iu, centerIndex);
    }
    filled += 1;
  }

  if (filled > 0) refreshNormals(result);
  return summarize("FillMeshHoles", before, result, `${filled} hole(s) capped`);
}

function clusterMesh(mesh: TriMeshData, cellSize: number): TriMeshData {
  const cell = sanitizeTolerance(cellSize);
  const result = emptyLike(mesh);
  result.edges = mesh.edges.map((e) => [...e] as Pt);
  const cells = new Map<string, number>();
  const sums: Array<{ sum: Pt; count: number }> = [];
  const remap: number[] = [];

  for (const position of mesh.positions) {
    const key = quantKey(position, cell);
    const existing = cells.get(key);
    if (existing !== undefined) {
      const entry = sums[existing] as { sum: Pt; count: number };
      entry.sum = ptAdd(entry.sum, position);
      entry.count += 1;
      remap.push(existing);
    } else {
      const index = sums.length;
      cells.set(key, index);
      sums.push({ sum: [position[0], position[1], position[2]], count: 1 });
      remap.push(index);
    }
  }

  result.positions = sums.map(({ sum, count }) => [
    sum[0] / count,
    sum[1] / count,
    sum[2] / count,
  ]);

  for (const tri of triangleIndices(mesh)) {
    const a = remap[tri[0]];
    const b = remap[tri[1]];
    const c = remap[tri[2]];
    if (a === undefined || b === undefined || c === undefined) continue;
    if (a === b || b === c || a === c) continue;
    const pa = result.positions[a];
    const pb = result.positions[b];
    const pc = result.positions[c];
    if (!pa || !pb || !pc) continue;
    if (ptLength(ptCross(ptSub(pb, pa), ptSub(pc, pa))) > AREA_EPSILON) {
      result.indices.push(a, b, c);
    }
  }
  refreshNormals(result);
  return result;
}

function boundingDiagonal(mesh: TriMeshData): number {
  if (mesh.positions.length === 0) return 0;
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  for (const point of mesh.positions) {
    for (let axis = 0; axis < 3; axis += 1) {
      const value = point[axis] as number;
      if (value < (min[axis] as number)) min[axis] = value;
      if (value > (max[axis] as number)) max[axis] = value;
    }
  }
  return ptLength(ptSub(max, min));
}

/** Vertex-clustering decimation toward `targetRatio` of the triangle count. */
export function reduceMesh(mesh: TriMeshData, targetRatio = 0.5): MeshEditResult {
  const before = meshSize(mesh);
  const triangleCount = before.triangles;
  if (triangleCount === 0 || !Number.isFinite(targetRatio)) {
    return summarize("ReduceMesh", before, cloneMesh(mesh), "nothing to reduce");
  }
  const ratio = Math.min(1, Math.max(0, targetRatio));
  if (ratio >= 1) return summarize("ReduceMesh", before, cloneMesh(mesh), "ratio 100%");
  const target = Math.floor(triangleCount * ratio);
  if (target === 0) {
    return summarize("ReduceMesh", before, emptyLike(mesh), "ratio 0%");
  }
  const diagonal = boundingDiagonal(mesh);
  let best: TriMeshData | null = null;
  let bestCount = -1;
  if (diagonal > 0 && Number.isFinite(diagonal)) {
    for (let step = 1; step <= 24; step += 1) {
      const candidate = clusterMesh(mesh, diagonal / 2 ** step);
      const count = triangleIndices(candidate).length;
      if (count <= target && count > bestCount) {
        best = candidate;
        bestCount = count;
      }
    }
  }
  if (!best) {
    best = clusterMesh(mesh, diagonal > 0 ? diagonal / 2 ** 24 : SPATIAL_EPSILON);
  }
  return summarize("ReduceMesh", before, best, `target ${Math.round(ratio * 100)}%`);
}

/** Full repair pipeline: weld, cull degenerates, unify winding, fill holes. */
export function repairMesh(mesh: TriMeshData, tolerance = SPATIAL_EPSILON): MeshEditResult {
  const before = meshSize(mesh);
  const tol = sanitizeTolerance(tolerance);
  const welded = weldMesh(mesh, tol).mesh;
  const removed = cullDegenerateFaces(welded);
  unifyWinding(welded);
  refreshNormals(welded);
  const filled = fillMeshHoles(welded, 1024).mesh;
  return summarize("RepairMesh", before, filled, `tolerance ${tol}, ${removed} degenerate face(s) removed`);
}
