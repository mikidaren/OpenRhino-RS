// This adapter serializes captured analytic inputs. It has no geometry solver:
// consumers must supply an explicit chart, ordered outer/inner loops and
// descriptors observed before tessellation or returned by Rust planar_query.
// It cannot turn a persisted CurveData.points, picked mesh, or selected curve ID
// into an analytic segment. Rust alone verifies closure, coplanarity and trims.
type UV = readonly [number, number];
type XYZ = readonly [number, number, number];

export interface ExactProfileFrameV2 {
  readonly origin: XYZ;
  readonly xAxis: XYZ;
  readonly yAxis: XYZ;
  readonly normal: XYZ;
}

export type ExactProfileSegmentV2 =
  | { readonly type: "line"; readonly start: UV; readonly end: UV }
  | { readonly type: "arc"; readonly center: UV; readonly radius: number;
      readonly startAngle: number; readonly sweepAngle: number };

export interface ExactPlanarProfileV2 {
  readonly bodyId: string;
  readonly frame: ExactProfileFrameV2;
  readonly outer: readonly ExactProfileSegmentV2[];
  readonly holes: readonly (readonly ExactProfileSegmentV2[])[];
}

export interface ExactProfileInputV2 extends ExactPlanarProfileV2 {
  readonly displacement: XYZ;
}

type Code = "invalid-request" | "invalid-loop" | "invalid-segment" | "mixed-frame" | "profile-limit";
type Rejected = { kind: "rejected"; code: Code };
type Result<Profile> = { kind: "ready"; profile: Profile } | Rejected;
type Bag = Record<string, unknown>;

const reject = (code: Code): Rejected => ({kind:"rejected",code});
const finite = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value);
const keys = (value: unknown, list: readonly string[]): value is Bag =>
  value !== null && typeof value === "object" && !Array.isArray(value) &&
  Object.keys(value).length === list.length && list.every(key => Object.prototype.hasOwnProperty.call(value, key));

function uv(value: unknown): UV | undefined {
  if (Array.isArray(value) && value.length === 2 && finite(value[0]) && finite(value[1])) return [value[0],value[1]];
}
function xyz(value: unknown): XYZ | undefined {
  if (Array.isArray(value) && value.length === 3 && finite(value[0]) && finite(value[1]) && finite(value[2])) return [value[0],value[1],value[2]];
}
function frameOf(value: unknown): ExactProfileFrameV2 | undefined {
  if (!keys(value, ["origin","xAxis","yAxis","normal"])) return;
  const origin=xyz(value.origin), xAxis=xyz(value.xAxis), yAxis=xyz(value.yAxis), normal=xyz(value.normal);
  if (origin && xAxis && yAxis && normal) return {origin,xAxis,yAxis,normal};
}

function readSegment(value: unknown, byRust: boolean): ExactProfileSegmentV2 | undefined {
  const kind = byRust ? "kind" : "type";

  if (keys(value, !byRust ? [kind,"start","end"] : [kind,"start","end","domain"]) && value[kind] === "line") {
    if (byRust && (!keys(value.domain,["min","max"]) || value.domain.min !== 0 || value.domain.max !== 1)) return;
    const start=uv(value.start), end=uv(value.end);
    if (start && end) return {type:"line",start,end};
  }

  if (
    !keys(value,!byRust ? [kind,"center","radius","startAngle","sweepAngle"] : [kind,"center","radius","angles","reversed"]) ||
    value[kind] !== "arc" || !finite(value.radius) || value.radius <= 0
  ) return;
  const center = uv(value.center);
  if (!center) return;
  if (!byRust && finite(value.startAngle) && finite(value.sweepAngle) && value.sweepAngle !== 0) {
    return {type:"arc",center,radius:value.radius,startAngle:value.startAngle,sweepAngle:value.sweepAngle};
  }
  if (byRust && keys(value.angles,["min","max"]) && typeof value.reversed === "boolean") {
    const {min,max} = value.angles;
    if (!finite(min) || !finite(max) || !(max > min) || !finite(max-min)) return;
    return {type:"arc",center,radius:value.radius,startAngle:value.reversed ? max : min,
      sweepAngle:value.reversed ? min-max : max-min};
  }
}

function asSegment(wrapper: unknown): ExactProfileSegmentV2 | undefined {
  if (!keys(wrapper, ["source","value"]) ||
      (wrapper.source !== "analytic-picker" && wrapper.source !== "rust-planar-query")) return;
  return readSegment(wrapper.value,wrapper.source === "rust-planar-query");
}

function sameChart(a: ExactProfileFrameV2,b: ExactProfileFrameV2): boolean {
  return (["origin","xAxis","yAxis","normal"] as const).every(k=>a[k].every((x,i)=>x===b[k][i]));
}

// Caller must already own this captured selection and its live document revision.
// Per-segment provenance distinguishes the two DTO shapes, not caller authority.
function buildAnalyticLoops(input: Bag, segmentOf = asSegment): Result<ExactPlanarProfileV2> {
  if (typeof input.bodyId !== "string" || !input.bodyId.trim() ||
      /\p{Cc}/u.test(input.bodyId) || new TextEncoder().encode(input.bodyId).length > 128 ||
      !Array.isArray(input.holes)) return reject("invalid-request");
  if (input.holes.length > 32) return reject("profile-limit");

  let frame: ExactProfileFrameV2 | undefined;
  const rings: ExactProfileSegmentV2[][] = [];
  let count = 0;
  for (const loop of [input.outer,...input.holes]) {
    if (!keys(loop,["frame","segments"]) || !Array.isArray(loop.segments) || loop.segments.length === 0) return reject("invalid-loop");
    const current = frameOf(loop.frame);
    if (!current) return reject("invalid-loop");
    if (frame && !sameChart(frame,current)) return reject("mixed-frame");
    frame ??= current;
    count += loop.segments.length;
    if (count > 256) return reject("profile-limit");
    const ring: ExactProfileSegmentV2[] = [];
    for (const captured of loop.segments) {
      const segment=segmentOf(captured);
      if (!segment) return reject("invalid-segment");
      ring.push(segment);
    }
    rings.push(ring);
  }
  const [outer,...holes] = rings;
  if (!frame || !outer) return reject("invalid-loop");
  return {kind:"ready",profile:{bodyId:input.bodyId,frame,outer,holes}};
}

/** Build the profile of a single Rust planar_srf request. No displacement,
 * fitted curve, app selection mutation, or locally generated surface. */
export function buildExactPlanarProfileV2(input: unknown): Result<ExactPlanarProfileV2> {
  return keys(input,["bodyId","outer","holes"]) ? buildAnalyticLoops(input) : reject("invalid-request");
}

export function buildExactProfileV2(input: unknown): Result<ExactProfileInputV2> {
  if (!keys(input,["bodyId","outer","holes","displacement"])) return reject("invalid-request");
  const displacement=xyz(input.displacement);
  if (!displacement) return reject("invalid-request");
  const result=buildAnalyticLoops(input);
  return result.kind === "ready" ? {kind:"ready",profile:{...result.profile,displacement}} : result;
}

/** Decode explicit user JSON only. No source curves or display samples are
 * inferred; the Rust operation still decides closure, overlap and trims. */
export function decodeExactPlanarProfileV2(input: unknown): Result<ExactPlanarProfileV2> {
  if (!keys(input,["bodyId","frame","outer","holes"]) || !Array.isArray(input.holes)) return reject("invalid-request");
  if (input.holes.length > 32) return reject("profile-limit");
  const capture = (segments: unknown) => ({frame:input.frame,segments});
  return buildAnalyticLoops({bodyId:input.bodyId,outer:capture(input.outer),holes:input.holes.map(capture)},
    value=>readSegment(value,false));
}
