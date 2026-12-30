import { emitSkpInstances, type Placement, type Primitive, type Run, type SkpOwner } from "./skpInstances";
import { buildInstancedScene, buildScene, checkIntegrity, create, createVff, parseSkp } from "openskp";
import type { CurveData, TriMeshData } from "../types/blueprint";

/**
 * Browser/Web-Worker SketchUp (.skp) import/export via openskp.
 *
 * Units & frames:
 * - openskp `buildScene` emits glTF Y-up metres `[x, y, z]`.
 * - TOMO3D scene space is Z-up metres. Import converts `[x, y, z]` ->
 *   `[x, -z, y]` (a proper rotation, determinant +1, so winding/normals
 *   stay outward) and normals likewise `[nx, -nz, ny]`.
 * - Export converts TOMO3D Z-up metres back to SketchUp Z-up inches by
 *   multiplying every coordinate by {@link INCHES_PER_METER}.
 */
export const INCHES_PER_METER = 1 / 0.0254;

const DEFAULT_VERTEX_BUDGET = 250_000;
const DEFAULT_TRIANGLE_BUDGET = 250_000;
/** Half of the 0.5 mm edge-error allowance, per vertex (see nativeExchange). */
const MAX_VERTEX_PRECISION_ERROR_M = 0.00025;
const CREASE_COS_THRESHOLD = 0.8660254037844386; // cos(30°)
const DEFAULT_COLOR: [number, number, number] = [170, 175, 182];
const CURVE_COLOR: [number, number, number] = [61, 211, 245];
const DEFAULT_LAYER_NAME = "Layer0";

type Pt3 = [number, number, number];

export interface SkpImportOptions {
  preserveComponentGroups?: boolean;
  includeHiddenLayers?: boolean;
  maxVertices?: number;
  maxTriangles?: number;
}

export interface SkpSceneImportResult {
  owners?: SkpOwner[];
  /** Total when the bounded diagnostic sample is truncated. */
  skippedCount?: number;
  version: string;
  meshes: TriMeshData[];
  curves: CurveData[];
  layers: Array<{ name: string; color: [number, number, number]; visible: boolean }>;
  skipped: Array<{ kind: string; name: string; reason: string }>;
  warnings: string[];
  stats: { meshes: number; curves: number; layers: number; triangles: number };
}

export interface SkpExportOptions {
  format?: "vff" | "2017";
  selectedOnly?: boolean;
  selectedMeshIds?: ReadonlySet<string>;
  selectedCurveIds?: ReadonlySet<string>;
  tessellateExact?: boolean;
}

export interface SkpExportInput {
  meshes: TriMeshData[];
  curves: CurveData[];
  layers?: Array<{ name: string; color?: [number, number, number] | string; visible?: boolean }>;
  hasExactBrep?: boolean;
}

/** Structural slice of a `gltfMaterials` entry (`SkpScene.gltfMaterials` is `unknown[]`). */
interface GltfMaterialLike {
  name?: unknown;
  texturePath?: unknown;
  pbrMetallicRoughness?: {
    baseColorFactor?: readonly number[];
    baseColorTexture?: number | null;
  } | null;
}

/** Common surface of openskp's `VffBuilder` and classic `SkpBuilder`. */
interface SkpBuilderLike {
  addLayer(name: string, options: { color: [number, number, number]; hidden: boolean }): number;
  addMaterial(name: string, rgba: readonly number[], opacity: number): number;
  addFace(points: readonly Pt3[], options: { material?: number; layer?: number }): void;
  addPolyline(points: readonly Pt3[], options: { closed?: boolean; layer?: number }): void;
  toBytes(): Uint8Array;
}

function clamp255(v: number): number {
  if (!Number.isFinite(v)) return 0;
  return Math.min(255, Math.max(0, Math.round(v)));
}

function clamp01(v: number): number {
  if (!Number.isFinite(v)) return 1;
  return Math.min(1, Math.max(0, v));
}

function sub(a: Pt3, b: Pt3): Pt3 {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}

function cross(a: Pt3, b: Pt3): Pt3 {
  return [
    a[1] * b[2] - a[2] * b[1],
    a[2] * b[0] - a[0] * b[2],
    a[0] * b[1] - a[1] * b[0],
  ];
}

function dot(a: Pt3, b: Pt3): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

function normalize(v: Pt3, fallback: Pt3 = [0, 0, 1]): Pt3 {
  const len = Math.hypot(v[0], v[1], v[2]);
  if (!Number.isFinite(len) || len === 0) return [...fallback];
  return [v[0] / len, v[1] / len, v[2] / len];
}

function containsAscii(bytes: Uint8Array, needle: string, limit: number): boolean {
  const end = Math.min(bytes.length - needle.length, limit);
  outer: for (let i = 0; i <= end; i += 1) {
    for (let j = 0; j < needle.length; j += 1) {
      if (bytes[i + j] !== needle.charCodeAt(j)) continue outer;
    }
    return true;
  }
  return false;
}

function containsPkSignature(bytes: Uint8Array, limit: number): boolean {
  const end = Math.min(bytes.length - 4, limit);
  for (let i = 0; i <= end; i += 1) {
    if (bytes[i] === 0x50 && bytes[i + 1] === 0x4b && bytes[i + 2] === 0x03 && bytes[i + 3] === 0x04) {
      return true;
    }
  }
  return false;
}

/**
 * Detects a SketchUp file by content: the Classic MFC header
 * `[0xFF, 0xFE, 0xFF, 0x0E]` followed by UTF-16LE `"SketchUp Model"`
 * (real VFF files carry the same prefix, with the `PK\x03\x04` ZIP
 * container starting shortly after), or a VFF ZIP container
 * (`PK\x03\x04`) carrying a `"SketchUp"` header string.
 */
export function isSkpBytes(bytes: Uint8Array): boolean {
  if (!bytes || typeof bytes.length !== "number" || bytes.length < 4) return false;
  const classicMagic =
    bytes[0] === 0xff && bytes[1] === 0xfe && bytes[2] === 0xff && bytes[3] === 0x0e;
  if (classicMagic) {
    try {
      const head = new TextDecoder("utf-16le").decode(
        bytes.subarray(4, Math.min(bytes.length, 4 + 128)),
      );
      if (head.includes("SketchUp Model")) return true;
    } catch {
      // fall through to the container check
    }
    // VFF files prepend the ZIP container right after the classic-style header.
    if (containsPkSignature(bytes, 4096)) return true;
    return false;
  }
  if (bytes[0] === 0x50 && bytes[1] === 0x4b && bytes[2] === 0x03 && bytes[3] === 0x04) {
    return containsAscii(bytes, "SketchUp", 65_536);
  }
  return false;
}

/**
 * Same Float32 precision-loss bound as `core/geometry/nativeExchange.ts`:
 * half a source ULP (in metres here) plus the Float32 rounding error of the
 * converted coordinate. Two endpoints bound the edge error by 0.5 mm, so a
 * single vertex must stay within half of that.
 */
function vertexPrecisionErrorM(x: number): number {
  const exponent = Math.max(-126, Math.floor(Math.log2(Math.abs(x))));
  return 2 ** (exponent - 24) + Math.abs(Math.fround(x) - x);
}

function computeVertexNormals(positions: Pt3[], indices: readonly number[]): Pt3[] {
  const acc: Pt3[] = positions.map(() => [0, 0, 0]);
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const a = positions[indices[i]];
    const b = positions[indices[i + 1]];
    const c = positions[indices[i + 2]];
    if (!a || !b || !c) continue;
    const n = cross(sub(b, a), sub(c, a));
    for (const idx of [indices[i], indices[i + 1], indices[i + 2]]) {
      const sum = acc[idx];
      if (sum) {
        sum[0] += n[0];
        sum[1] += n[1];
        sum[2] += n[2];
      }
    }
  }
  return acc.map((n) => normalize(n));
}

/**
 * Boundary edges (used by only one triangle) plus crease edges (shared by
 * two triangles whose dihedral angle exceeds 30°), as flat position pairs.
 * Edges are keyed by endpoint coordinates so duplicated soup vertices still
 * match up.
 */
function buildBoundaryCreaseEdges(positions: Pt3[], indices: readonly number[]): Pt3[] {
  interface EdgeInfo {
    a: Pt3;
    b: Pt3;
    n1: Pt3;
    n2: Pt3 | null;
    count: number;
  }
  const keyOf = (p: Pt3) => `${p[0].toFixed(6)},${p[1].toFixed(6)},${p[2].toFixed(6)}`;
  const map = new Map<string, EdgeInfo>();
  const addEdge = (pa: Pt3, pb: Pt3, faceNormal: Pt3) => {
    const ka = keyOf(pa);
    const kb = keyOf(pb);
    const key = ka < kb ? `${ka}|${kb}` : `${kb}|${ka}`;
    const existing = map.get(key);
    if (existing) {
      existing.count += 1;
      if (!existing.n2) existing.n2 = faceNormal;
    } else {
      map.set(key, { a: pa, b: pb, n1: faceNormal, n2: null, count: 1 });
    }
  };
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const a = positions[indices[i]];
    const b = positions[indices[i + 1]];
    const c = positions[indices[i + 2]];
    if (!a || !b || !c) continue;
    const n = normalize(cross(sub(b, a), sub(c, a)));
    addEdge(a, b, n);
    addEdge(b, c, n);
    addEdge(c, a, n);
  }
  const edges: Pt3[] = [];
  for (const e of map.values()) {
    const boundary = e.count !== 2;
    const crease = e.count === 2 && e.n2 !== null && dot(e.n1, e.n2) < CREASE_COS_THRESHOLD;
    if (boundary || crease) edges.push(e.a, e.b);
  }
  return edges;
}

function errorMessage(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export function importSkpBytes(bytes: Uint8Array, options?: SkpImportOptions): SkpSceneImportResult {
  if (!isSkpBytes(bytes)) {
    throw new Error("ImportSKP: not a valid SketchUp (.skp) file (unrecognised header); the file may be corrupt.");
  }

  let model: ReturnType<typeof parseSkp>;
  try {
    model = parseSkp(bytes);
  } catch (e) {
    throw new Error(`ImportSKP: failed to parse SKP file: ${errorMessage(e)}`);
  }
  let scene: ReturnType<typeof buildScene> | ReturnType<typeof buildInstancedScene>;
  try {
    scene = options?.preserveComponentGroups ? buildInstancedScene(bytes) : buildScene(bytes);
  } catch (e) {
    throw new Error(`ImportSKP: failed to build SKP scene: ${errorMessage(e)}`);
  }

  const includeHidden = options?.includeHiddenLayers === true;
  const maxVertices = options?.maxVertices ?? DEFAULT_VERTEX_BUDGET;
  const maxTriangles = options?.maxTriangles ?? DEFAULT_TRIANGLE_BUDGET;

  const skipped: SkpSceneImportResult["skipped"] = [];
  const warnings: string[] = [];
  // One shared definition can produce thousands of identical diagnostics.
  const detailLimit = options?.preserveComponentGroups ? 256 : Infinity;
  let skippedCount = 0;
  function recordSkip(item: SkpSceneImportResult["skipped"][number]) {
    skippedCount++;
    if (skipped.length < detailLimit) skipped.push(item);
  }
  function warn(message: string) {
    if (warnings.length < detailLimit) warnings.push(message);
  }

  // Layers from the parsed model, reconciled with buildScene's visibility map.
  const layers = new Map<string, { name: string; color: Pt3; visible: boolean }>();
  for (const layer of model.layers) {
    if (!layer.name) continue;
    layers.set(layer.name, {
      name: layer.name,
      color: [clamp255(layer.color.r), clamp255(layer.color.g), clamp255(layer.color.b)],
      visible: !layer.hidden,
    });
  }
  for (const [name, hidden] of Object.entries(scene.layerHidden ?? {})) {
    const existing = layers.get(name);
    if (existing) {
      existing.visible = !hidden;
    } else {
      layers.set(name, { name, color: [...DEFAULT_COLOR], visible: !hidden });
    }
  }
  const ensureLayer = (name: string) => {
    if (!layers.has(name)) {
      layers.set(name, { name, color: [...DEFAULT_COLOR], visible: true });
    }
    return layers.get(name) as { name: string; color: Pt3; visible: boolean };
  };
  const layerHidden = (name: string) => layers.get(name)?.visible === false;

  // Textured materials are imported as flat colours only; record them.
  const gltfMaterials = (scene.gltfMaterials ?? []) as unknown as GltfMaterialLike[];
  gltfMaterials.forEach((mat, i) => {
    const textured =
      (typeof mat.texturePath === "string" && mat.texturePath.length > 0) ||
      (mat.pbrMetallicRoughness?.baseColorTexture != null);
    if (textured) {
      const name = typeof mat.name === "string" && mat.name ? mat.name : `material-${i}`;
      recordSkip({
        kind: "material",
        name,
        reason: `Textured material "${name}" imported as flat colour; texture image not imported.`,
      });
      warn(`Textured material "${name}" imported as flat colour; texture image not imported.`);
    }
  });

  // Section planes have no editable TOMO3D mapping.
  for (const definition of model.definitions?.values?.() ?? []) {
    for (const plane of definition?.sectionPlanes ?? []) {
      recordSkip({
        kind: "section-plane",
        name: plane.name || plane.label || "SectionPlane",
        reason: "Section planes are not imported.",
      });
    }
  }

  const meshes: TriMeshData[] = [];
  const curves: CurveData[] = [];
  let usedVertices = 0;
  let usedTriangles = 0;

  function emitMesh(prim: Primitive, name: string, layer: string, placement?: Placement) {
    // Back copies of unpainted faces duplicate the front primitive.
    if (prim.unpaintedBack) return;
    if (!includeHidden && layerHidden(layer)) return;
    ensureLayer(layer);

    if (!prim?.positions || typeof prim.positions.length !== "number" || !prim?.indices || typeof prim.indices.length !== "number") {
      recordSkip({ kind: "mesh", name, reason: "Degenerate primitive: malformed vertex/index buffers." });
      return;
    }
    const vertexCount = Math.floor(prim.positions.length / 3);
    const triangleCount = Math.floor(prim.indices.length / 3);
    if (vertexCount === 0 || triangleCount === 0 || prim.positions.length % 3 !== 0) {
      recordSkip({ kind: "mesh", name, reason: "Degenerate primitive: empty or malformed vertex/index buffers." });
      return;
    }
    if (usedVertices + vertexCount > maxVertices || usedTriangles + triangleCount > maxTriangles) {
      const reason = `Vertex/triangle budget exceeded (max ${maxVertices} vertices / ${maxTriangles} triangles); mesh skipped.`;
      recordSkip({ kind: "mesh", name, reason });
      warn(`SKP mesh "${name}" skipped: ${reason}`);
      return;
    }

    const positions: Pt3[] = [];
    let nonFinite = false;
    let precisionLoss = false;
    for (let v = 0; v < vertexCount; v += 1) {
      const px = prim.positions[v * 3], py = prim.positions[v * 3 + 1], pz = prim.positions[v * 3 + 2];
      const point: Pt3 = placement ? placement.point(px, py, pz) : [px, -pz, py];
      const [x, y, z] = point;
      if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) {
        nonFinite = true;
        break;
      }
      const error = Math.hypot(
        vertexPrecisionErrorM(x),
        vertexPrecisionErrorM(y),
        vertexPrecisionErrorM(z),
      );
      if (error > MAX_VERTEX_PRECISION_ERROR_M) {
        precisionLoss = true;
        break;
      }
      // Match baked Float32 mesh buffers after the world precision check.
      // This also drops triangles that collapse on the renderer’s precision grid.
      positions.push(placement ? [Math.fround(x), Math.fround(y), Math.fround(z)] : point);
    }
    if (nonFinite) {
      recordSkip({ kind: "mesh", name, reason: "Degenerate primitive: non-finite vertex coordinates." });
      return;
    }
    if (precisionLoss) {
      const reason =
        "Mesh precision: >0.5 mm risk. 网格远离原点，请在源文件选用局部基点另存；TOMO 不自动改坐标。";
      recordSkip({ kind: "mesh", name, reason });
      warn(`SKP mesh "${name}" skipped: ${reason}`);
      return;
    }

    const indices: number[] = [];
    for (let t = 0; t < triangleCount; t += 1) {
      const a = prim.indices[t * 3];
      const b = prim.indices[t * 3 + 1];
      const c = prim.indices[t * 3 + 2];
      if (
        !Number.isInteger(a) || !Number.isInteger(b) || !Number.isInteger(c) ||
        a < 0 || b < 0 || c < 0 || a >= vertexCount || b >= vertexCount || c >= vertexCount
      ) {
        continue;
      }
      const pa = positions[a];
      const pb = positions[b];
      const pc = positions[c];
      if (!pa || !pb || !pc) continue;
      const n = cross(sub(pb, pa), sub(pc, pa));
      if (Math.hypot(n[0], n[1], n[2]) === 0) continue; // zero-area triangle
      if (placement?.mirrored) indices.push(a, c, b);
      else indices.push(a, b, c);
    }
    if (indices.length === 0) {
      recordSkip({ kind: "mesh", name, reason: "Degenerate primitive: no non-degenerate triangles." });
      return;
    }

    // Outward normals: transform source normals the same way, else recompute.
    let normals: Pt3[] | null = null;
    if (prim.normals && prim.normals.length === vertexCount * 3) {
      const converted: Pt3[] = [];
      let usable = true;
      for (let v = 0; v < vertexCount; v += 1) {
        const nx = prim.normals[v * 3];
        const ny = prim.normals[v * 3 + 1];
        const nz = prim.normals[v * 3 + 2];
        if (!Number.isFinite(nx) || !Number.isFinite(ny) || !Number.isFinite(nz)) {
          usable = false;
          break;
        }
        const len = Math.hypot(nx, ny, nz);
        if (len === 0) {
          usable = false;
          break;
        }
        const normal: Pt3 | null = placement ? placement.normal(nx, ny, nz) : [nx / len, -nz / len, ny / len];
        if (!normal) { usable = false; break; }
        converted.push(normal);
      }
      if (usable) normals = converted;
    }
    if (!normals) normals = computeVertexNormals(positions, indices);

    const mat = gltfMaterials[prim.materialIndex];
    const factor = mat?.pbrMetallicRoughness?.baseColorFactor;
    const color: Pt3 = factor && factor.length >= 3
      ? [clamp255(factor[0] * 255), clamp255(factor[1] * 255), clamp255(factor[2] * 255)]
      : [...DEFAULT_COLOR];
    const opacity = factor && factor.length >= 4 ? clamp01(factor[3]) : 1;

    usedVertices += vertexCount;
    usedTriangles += indices.length / 3;
    meshes.push({
      id: `skp-mesh-${meshes.length}`,
      name,
      layer,
      color,
      positions,
      normals,
      indices,
      edges: buildBoundaryCreaseEdges(positions, indices),
      opacity,
    });
    return meshes.length - 1;
  }

  function emitCurve(curveSet: Run, name: string, layer: string, placement?: Placement) {
    if (!includeHidden && layerHidden(layer)) return;
    const layerInfo = ensureLayer(layer);

    const minPoints = curveSet.closed ? 3 : 2;
    if (!Array.isArray(curveSet.pointsM) || curveSet.pointsM.length < minPoints) {
      recordSkip({ kind: "curve", name, reason: "Degenerate curve: insufficient points." });
      return;
    }
    if (usedVertices + curveSet.pointsM.length > maxVertices) {
      const reason = `Vertex budget exceeded (max ${maxVertices}); curve skipped.`;
      recordSkip({ kind: "curve", name, reason });
      warn(`SKP curve "${name}" skipped: ${reason}`);
      return;
    }
    const points: CurveData["points"] = [];
    let nonFinite = false;
    for (const p of curveSet.pointsM) {
      const [x, y, z] = placement ? placement.point(...p) : [p[0], -p[2], p[1]];
      if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) {
        nonFinite = true;
        break;
      }
      points.push({ x, y, z });
    }
    if (nonFinite) {
      recordSkip({ kind: "curve", name, reason: "Degenerate curve: non-finite coordinates." });
      return;
    }
    usedVertices += points.length;
    curves.push({
      id: `skp-crv-${curves.length}`,
      name,
      layer,
      color: [...layerInfo.color] as Pt3,
      points,
      closed: curveSet.closed,
      kind: curveSet.closed ? "Polygon" : "Polyline",
    });
    return curves.length - 1;
  }

  let owners: SkpOwner[] | undefined;
  if ("meshResources" in scene) {
    owners = emitSkpInstances(scene, model, (name, reason, priority) => {
      if (priority) {
        skippedCount++;
        skipped.unshift({ kind: "component", name, reason });
        warnings.unshift(reason);
        if (skipped.length > detailLimit) skipped.pop();
        if (warnings.length > detailLimit) warnings.pop();
        return;
      }
      recordSkip({ kind: "component", name, reason });
      warn(`SKP "${name}": ${reason}`);
    }, name => !includeHidden && layerHidden(name), emitMesh, emitCurve);
  } else {
    const { meshIndex } = scene;
    (scene.glbPrimitives ?? []).forEach((prim, index) => {
      const meta = prim.geomName ? meshIndex?.[prim.geomName] : undefined;
      emitMesh(prim, meta?.name || prim.geomName || `mesh-${index}`, meta?.layer || DEFAULT_LAYER_NAME);
    });
    for (const run of scene.curveSets ?? []) {
      emitCurve(run, run.name || "curve", run.layer || DEFAULT_LAYER_NAME);
    }
  }
  const layerList = [...layers.values()];
  return {
    ...(owners ? { owners } : {}),
    ...(skippedCount > skipped.length ? { skippedCount } : {}),
    version: model.version ?? "",
    meshes,
    curves,
    layers: layerList,
    skipped,
    warnings,
    stats: {
      meshes: meshes.length,
      curves: curves.length,
      layers: layerList.length,
      triangles: usedTriangles,
    },
  };
}

function parseExportLayerColor(
  color: [number, number, number] | string | undefined,
): [number, number, number] {
  if (!color) return [...DEFAULT_COLOR];
  if (Array.isArray(color)) {
    return [clamp255(color[0]), clamp255(color[1]), clamp255(color[2])];
  }
  const text = color.trim();
  const hex6 = /^#?([0-9a-fA-F]{6})$/.exec(text);
  if (hex6) {
    const v = parseInt(hex6[1], 16);
    return [(v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff];
  }
  const hex3 = /^#([0-9a-fA-F]{3})$/.exec(text);
  if (hex3) {
    const [r, g, b] = [...hex3[1]].map((ch) => parseInt(ch + ch, 16));
    return [clamp255(r), clamp255(g), clamp255(b)];
  }
  const rgb = /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)/i.exec(text);
  if (rgb) {
    return [clamp255(Number(rgb[1])), clamp255(Number(rgb[2])), clamp255(Number(rgb[3]))];
  }
  return [...DEFAULT_COLOR];
}

function sanitizeMaterialBase(name: string): string {
  const clean = name.replace(/[^\w\- ]+/g, "_").replace(/\s+/g, " ").trim();
  return clean || "material";
}

/** TOMO3D Z-up metres -> SketchUp Z-up inches. */
function toInches(p: Pt3): Pt3 {
  return [p[0] * INCHES_PER_METER, p[1] * INCHES_PER_METER, p[2] * INCHES_PER_METER];
}

export function exportSceneToSkp(input: SkpExportInput, options?: SkpExportOptions): Uint8Array {
  if (input.hasExactBrep && !options?.tessellateExact) {
    throw new Error(
      "ExportSKP: exact B-Rep solids require TessellateExact=Yes before exporting to SketchUp triangle meshes.",
    );
  }

  const meshes = options?.selectedOnly
    ? input.meshes.filter((m) => options.selectedMeshIds?.has(m.id) ?? false)
    : [...input.meshes];
  const curves = options?.selectedOnly
    ? input.curves.filter((c) => c.id !== undefined && (options.selectedCurveIds?.has(c.id) ?? false))
    : [...input.curves];

  if (meshes.length === 0 && curves.length === 0) {
    throw new Error("ExportSKP: nothing to export (no meshes or curves selected).");
  }

  for (const mesh of meshes) {
    if (!Array.isArray(mesh?.positions)) {
      throw new Error(`ExportSKP: malformed mesh "${mesh?.name ?? "mesh"}".`);
    }
    for (const p of mesh.positions) {
      if (!Array.isArray(p) || !Number.isFinite(p[0]) || !Number.isFinite(p[1]) || !Number.isFinite(p[2])) {
        throw new Error(`ExportSKP: non-finite vertex coordinate in mesh "${mesh.name}".`);
      }
    }
  }
  for (const curve of curves) {
    if (!Array.isArray(curve?.points)) {
      throw new Error(`ExportSKP: malformed curve "${curve?.name ?? curve?.id ?? "curve"}".`);
    }
    for (const p of curve.points) {
      if (!p || !Number.isFinite(p.x) || !Number.isFinite(p.y) || !Number.isFinite(p.z)) {
        throw new Error(`ExportSKP: non-finite curve coordinate in curve "${curve.name ?? curve.id ?? "curve"}".`);
      }
    }
  }

  const format = options?.format ?? "vff";
  const builder: SkpBuilderLike = format === "2017" ? create() : createVff();

  // Register every material and layer BEFORE any face/polyline. The classic
  // 2017 writer is stricter still: addMaterial must be called before any
  // addLayer call, so materials go first for both formats.
  const materialHandles = new Map<string, number>();
  const usedMaterialNames = new Set<string>();
  const materialHandleFor = (mesh: TriMeshData): number => {
    const opacity = clamp01(mesh.opacity ?? 1);
    const srcColor = Array.isArray(mesh.color) ? mesh.color : [];
    const color: Pt3 = [
      clamp255(srcColor[0]),
      clamp255(srcColor[1]),
      clamp255(srcColor[2]),
    ];
    const key = `${color[0]},${color[1]},${color[2]},${opacity}`;
    const existing = materialHandles.get(key);
    if (existing !== undefined) return existing;
    const base = sanitizeMaterialBase(mesh.name || "material");
    let name = `${base}_mat`;
    let suffix = 2;
    while (usedMaterialNames.has(name)) {
      name = `${base}_mat_${suffix}`;
      suffix += 1;
    }
    usedMaterialNames.add(name);
    const handle = builder.addMaterial(name, color, opacity);
    materialHandles.set(key, handle);
    return handle;
  };
  const meshMaterials = meshes.map((mesh) => materialHandleFor(mesh));

  const layerHandles = new Map<string, number>();
  const registerLayer = (name: string, color?: [number, number, number] | string, visible?: boolean) => {
    if (layerHandles.has(name)) return layerHandles.get(name) as number;
    const handle = builder.addLayer(name, {
      color: parseExportLayerColor(color),
      hidden: visible === false,
    });
    layerHandles.set(name, handle);
    return handle;
  };
  for (const layer of input.layers ?? []) {
    if (!layer.name) continue;
    registerLayer(layer.name, layer.color, layer.visible);
  }
  for (const mesh of meshes) registerLayer(mesh.layer || DEFAULT_LAYER_NAME);
  for (const curve of curves) registerLayer(curve.layer || DEFAULT_LAYER_NAME);

  let written = 0;

  meshes.forEach((mesh, meshIndex) => {
    const layer = layerHandles.get(mesh.layer || DEFAULT_LAYER_NAME);
    const material = meshMaterials[meshIndex];
    for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
      const a = mesh.indices[i];
      const b = mesh.indices[i + 1];
      const c = mesh.indices[i + 2];
      if (
        !Number.isInteger(a) || !Number.isInteger(b) || !Number.isInteger(c) ||
        a < 0 || b < 0 || c < 0 ||
        a >= mesh.positions.length || b >= mesh.positions.length || c >= mesh.positions.length
      ) {
        continue;
      }
      const pa = mesh.positions[a];
      const pb = mesh.positions[b];
      const pc = mesh.positions[c];
      if (!pa || !pb || !pc) continue;
      const n = cross(sub(pb, pa), sub(pc, pa));
      if (Math.hypot(n[0], n[1], n[2]) === 0) continue; // degenerate triangle
      builder.addFace([toInches(pa), toInches(pb), toInches(pc)], { material, layer });
      written += 1;
    }
  });

  for (const curve of curves) {
    const layer = layerHandles.get(curve.layer || DEFAULT_LAYER_NAME);
    const pts: Pt3[] = [];
    for (const p of curve.points) {
      const converted = toInches([p.x, p.y, p.z]);
      const prev = pts[pts.length - 1];
      if (prev && prev[0] === converted[0] && prev[1] === converted[1] && prev[2] === converted[2]) {
        continue;
      }
      pts.push(converted);
    }
    if (curve.closed && pts.length > 1) {
      const first = pts[0];
      const last = pts[pts.length - 1];
      if (first[0] === last[0] && first[1] === last[1] && first[2] === last[2]) pts.pop();
    }
    if (pts.length < (curve.closed ? 3 : 2)) continue;
    builder.addPolyline(pts, { closed: curve.closed, layer });
    written += 1;
  }

  if (written === 0) {
    throw new Error("ExportSKP: nothing exportable (all geometry is degenerate).");
  }

  const bytes = builder.toBytes();
  if (format === "vff" && !checkIntegrity(bytes)) {
    throw new Error("ExportSKP: VFF integrity check failed.");
  }
  return bytes;
}
