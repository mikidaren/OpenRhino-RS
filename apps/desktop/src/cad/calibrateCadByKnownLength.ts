import { parseModelLength, type MeasurementUnit } from "../core/measurement";

type Point = readonly [number, number, number];
export type CadCalibrationSource = Readonly<{ id: string; sha256: string }>;
export type RawCadCalibrationPoint = Readonly<{
  space: "dxf-model-wcs-raw";
  source: CadCalibrationSource;
  position: Point;
}>;
export type RawCadCalibrationEndpoint = RawCadCalibrationPoint & Readonly<{
  // Root model-space entity ordinal, followed by nested INSERT/entity ordinals.
  entityPath: readonly number[];
  endpoint: 0 | 1;
}>;
export type CadKnownLength = Readonly<{
  value: number;
  unit: MeasurementUnit;
  confirmedByUser: true;
  basis: "drawing-dimension" | "site-measurement" | "verified-specification";
  reference: string;
}>;
export type CadCalibrationMode =
  | Readonly<{ kind: "preserve-source-origin" }>
  | Readonly<{ kind: "anchor-first-endpoint"; firstEndpointMetres: Point }>;
export type CadCalibrationTransform = Readonly<{
  source: CadCalibrationSource;
  metresPerRawUnit: number;
  rawOrigin: Point;
  worldOriginMetres: Point;
}>;
export type CadCalibrationEvidenceDraft = Readonly<{
  schema: "tomo.cad-length-calibration/1";
  source: CadCalibrationSource;
  endpoints: readonly [RawCadCalibrationEndpoint, RawCadCalibrationEndpoint];
  rawLength: number;
  known: CadKnownLength;
  knownMetres: number;
  mode: CadCalibrationMode;
  transform: CadCalibrationTransform;
}>;
type CalibrationFailure = "unbound-source" | "invalid-endpoint" | "degenerate-span" |
  "unconfirmed-length" | "invalid-mode" | "unrepresentable-transform";
type CalibrationResult =
  | { ok: false; reason: CalibrationFailure }
  | { ok: true; metresPerRawUnit: number; transform: CadCalibrationTransform; evidence: CadCalibrationEvidenceDraft };

const units = new Set<MeasurementUnit>(["m", "mm", "cm", "ft", "in"]);
const bases = new Set<CadKnownLength["basis"]>(["drawing-dimension", "site-measurement", "verified-specification"]);
const zero: Point = [0, 0, 0];
const refuse = (reason: CalibrationFailure): CalibrationResult => ({ ok: false, reason });

function validSource(source: CadCalibrationSource): boolean {
  return !!source && typeof source.id === "string" && /^[a-zA-Z0-9_.-]{1,96}$/.test(source.id) &&
    typeof source.sha256 === "string" && /^[0-9a-f]{64}$/i.test(source.sha256);
}
function sameSource(a: CadCalibrationSource, b: CadCalibrationSource): boolean {
  return validSource(a) && validSource(b) && a.id === b.id && a.sha256.toLowerCase() === b.sha256.toLowerCase();
}
function finitePoint(point: Point): boolean {
  return Array.isArray(point) && point.length === 3 &&
    Number.isFinite(point[0]) && Number.isFinite(point[1]) && Number.isFinite(point[2]);
}
function validEndpoint(point: RawCadCalibrationEndpoint): boolean {
  return finitePoint(point.position) && (point.endpoint === 0 || point.endpoint === 1) &&
    Array.isArray(point.entityPath) && point.entityPath.length > 0 && point.entityPath.length <= 32 &&
    [...point.entityPath].every(n => Number.isSafeInteger(n) && n >= 0);
}
const normalZero = (n: number) => n === 0 ? 0 : n;
const copiedPoint = (p: Point): Point => [normalZero(p[0]), normalZero(p[1]), normalZero(p[2])];
const distance = (a: Point, b: Point): number => Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);

/** Apply only to points explicitly tagged as raw and bound to this incoming source. */
export function transformCalibratedCadPoint(
  transform: CadCalibrationTransform, point: RawCadCalibrationPoint,
): Point | null {
  if (!transform || !point || point.space !== "dxf-model-wcs-raw" || !sameSource(point.source, transform.source) ||
      !finitePoint(point.position) || !finitePoint(transform.rawOrigin) || !finitePoint(transform.worldOriginMetres) ||
      !(transform.metresPerRawUnit > 0) || !Number.isFinite(transform.metresPerRawUnit)) return null;
  const [x, y, z] = point.position;
  const [a, b, c] = transform.rawOrigin;
  const [u, v, w] = transform.worldOriginMetres;
  const k = transform.metresPerRawUnit;
  const world: Point = [u + (x - a) * k, v + (y - b) * k, w + (z - c) * k];
  return finitePoint(world) ? copiedPoint(world) : null;
}

/**
 * Stage a uniform length-based DXF calibration. Callers must obtain endpoints
 * from the original raw source, and get explicit user confirmation of the
 * known straight-line length. No source bytes, scene, or document are changed;
 * provenance remains a draft until its surrounding import is committed.
 */
export function calibrateCadByKnownLength(input: Readonly<{
  source: CadCalibrationSource;
  endpoints: readonly [RawCadCalibrationEndpoint, RawCadCalibrationEndpoint];
  known: CadKnownLength;
  mode: CadCalibrationMode;
}> | null | undefined): CalibrationResult {
  if (!input || typeof input !== "object") return refuse("invalid-endpoint");
  const { source, endpoints, known, mode } = input;
  if (!Array.isArray(endpoints) || endpoints.length !== 2) return refuse("invalid-endpoint");
  const [a, b] = endpoints;
  if (!a || !b || a.space !== "dxf-model-wcs-raw" || b.space !== "dxf-model-wcs-raw" ||
      !sameSource(source, a.source) || !sameSource(source, b.source)) return refuse("unbound-source");
  if (!validEndpoint(a) || !validEndpoint(b)) return refuse("invalid-endpoint");
  if (a.endpoint === b.endpoint && a.entityPath.length === b.entityPath.length &&
      a.entityPath.every((ordinal, i) => ordinal === b.entityPath[i])) return refuse("degenerate-span");
  const span = distance(a.position, b.position);
  // Reject spans near the floating-point resolution of their differing axes.
  const lostResolution = Math.hypot(...a.position.map((value, i) =>
    value === b.position[i] ? 0 : Math.max(Math.abs(value), Math.abs(b.position[i])) * Number.EPSILON * 8));
  if (!(span > lostResolution) || !Number.isFinite(span)) return refuse("degenerate-span");
  if (!known || known.confirmedByUser !== true || !units.has(known.unit) || !bases.has(known.basis) ||
      !Number.isFinite(known.value) || known.value <= 0 ||
      typeof known.reference !== "string" || !known.reference.trim() || known.reference.length > 256 ||
      /[\u0000-\u001f]/.test(known.reference)) return refuse("unconfirmed-length");
  const knownMetres = parseModelLength(`${known.value} ${known.unit}`);
  if (knownMetres === null || knownMetres <= 0) return refuse("unconfirmed-length");
  const k = knownMetres / span;
  if (!(k > 0) || !Number.isFinite(k)) return refuse("unrepresentable-transform");

  let recordedMode: CadCalibrationMode;
  if (mode?.kind === "preserve-source-origin") recordedMode = { kind: mode.kind };
  else if (mode?.kind === "anchor-first-endpoint" && finitePoint(mode.firstEndpointMetres))
    recordedMode = { kind: mode.kind, firstEndpointMetres: copiedPoint(mode.firstEndpointMetres) };
  else return refuse("invalid-mode");

  const normalizedSource: CadCalibrationSource = { id: source.id, sha256: source.sha256.toLowerCase() };
  const anchored = recordedMode.kind === "anchor-first-endpoint";
  const transform: CadCalibrationTransform = {
    source: normalizedSource, metresPerRawUnit: k,
    rawOrigin: copiedPoint(anchored ? a.position : zero),
    worldOriginMetres: copiedPoint(recordedMode.kind === "anchor-first-endpoint" ? recordedMode.firstEndpointMetres : zero),
  };
  const worldA = transformCalibratedCadPoint(transform, a);
  const worldB = transformCalibratedCadPoint(transform, b);
  if (!worldA || !worldB) return refuse("unrepresentable-transform");
  const mappedSpan = distance(worldA, worldB);
  if (!(mappedSpan > 0) || Math.abs(mappedSpan / knownMetres - 1) > 1e-6)
    return refuse("unrepresentable-transform");

  const record = (p: RawCadCalibrationEndpoint): RawCadCalibrationEndpoint => ({
    space: p.space, source: normalizedSource, position: copiedPoint(p.position),
    entityPath: [...p.entityPath], endpoint: p.endpoint,
  });
  return { ok: true, metresPerRawUnit: k, transform, evidence: {
    schema: "tomo.cad-length-calibration/1", source: normalizedSource,
    endpoints: [record(a), record(b)], rawLength: span, knownMetres,
    known: { value: known.value, unit: known.unit, confirmedByUser: true,
      basis: known.basis, reference: known.reference.trim() },
    mode: recordedMode, transform,
  } };
}
