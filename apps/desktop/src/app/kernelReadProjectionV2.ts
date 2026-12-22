import {readKernelDocumentGraphV2,type KernelDocumentGraphDisplayV2} from "./kernelDocumentGraphV2";
type Tuple = readonly [number, number, number];
type Xyz = Readonly<{x: number; y: number; z: number}>;

export type KernelReadLeaseV2 = Readonly<{documentId: string; revision: number}>;
export type KernelDisplayPlacementV2 = Readonly<{origin: Xyz; x_axis: Xyz; y_axis: Xyz; normal: Xyz}>;
export type KernelRenderCacheV2 = Readonly<{
  bodyId: string;
  placement: KernelDisplayPlacementV2;
  positions: readonly Tuple[];
  normals: readonly Tuple[];
  indices: readonly number[];
  edges: readonly Tuple[];
  triangleFaceIds: readonly string[];
  edgeSegmentIds: readonly string[];
}>;
/** A committed line's presentation only; never an authoring or body-pick target. */
export type KernelPointCacheV2 = Readonly<{entityId:string;point:Xyz}>;
export type KernelLineRenderCacheV2 = Readonly<{
  entityId: string;
  representation: "line";
  placement: KernelDisplayPlacementV2;
  positions: readonly [Tuple, Tuple];
}>;
/** Rust-derived tessellation of one rational curve, never its control net. */
export type KernelCurveRenderCacheV2 = KernelLineRenderCacheV2 | Readonly<{
  entityId: string;
  representation: "nurbs_polyline" | "conic_polyline";
  placement: KernelDisplayPlacementV2;
  positions: readonly Tuple[];
}>;
export type KernelUnavailableDisplayV2 = Readonly<{
  entityId: string;
  kind: "body" | "curve";
  code: string;
  message?: string;
}>;
type NativeReadyGraph = Extract<KernelDocumentGraphDisplayV2,{status:"ready"}>;
type ProjectedNativeGraphV2 = Extract<KernelDocumentGraphDisplayV2,{status:"unavailable"}> |
  (Omit<NativeReadyGraph,"definitionViews"> & Readonly<{
    definitionViews:readonly Readonly<{objectId:string;cache:KernelRenderCacheV2|KernelCurveRenderCacheV2|KernelPointCacheV2}>[];
  }>);
export type KernelReadProjectionV2 = KernelReadLeaseV2 & Readonly<{
  caches: readonly KernelRenderCacheV2[];
  pointCaches?:readonly KernelPointCacheV2[];
  curveCaches?: readonly KernelCurveRenderCacheV2[];
  documentGraph?: ProjectedNativeGraphV2;
  unavailable: readonly KernelUnavailableDisplayV2[];
  undoDepth: number;
  redoDepth: number;
}>;
export type KernelDisplayPickV2 = KernelReadLeaseV2 & Readonly<{bodyId: string; kind: "face" | "edge"; id: string}>;

const record = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === "object" && !Array.isArray(value);
const counter = (value: unknown): value is number =>
  typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
const finite = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value);
// Rust topology/entity IDs are opaque strings. Even decimal-looking IDs must not become numbers.
const identity = (value: unknown): value is string => typeof value === "string" && value.length > 0;

function cloneXyz(value: unknown): Xyz | undefined {
  if (!record(value)) return;
  const {x, y, z} = value;
  if (finite(x) && finite(y) && finite(z)) return Object.freeze({x, y, z});
}

function clonePlacement(value: unknown): KernelDisplayPlacementV2 | undefined {
  if (!record(value)) return;
  const origin = cloneXyz(value.origin);
  const x_axis = cloneXyz(value.x_axis);
  const y_axis = cloneXyz(value.y_axis);
  const normal = cloneXyz(value.normal);
  if (origin && x_axis && y_axis && normal) return Object.freeze({origin, x_axis, y_axis, normal});
}

function cloneTuples(value: unknown): readonly Tuple[] | undefined {
  if (!Array.isArray(value)) return;
  const tuples: Tuple[] = [];
  for (const row of value) {
    if (!Array.isArray(row) || row.length !== 3) return;
    const [x, y, z] = row;
    if (!finite(x) || !finite(y) || !finite(z)) return;
    tuples.push(Object.freeze([x, y, z] as const));
  }
  return Object.freeze(tuples);
}

function cloneVector<T>(value: unknown, accept: (item: unknown) => item is T): readonly T[] | undefined {
  if (!Array.isArray(value)) return;
  const result: T[] = [];
  for (const item of value) {
    if (!accept(item)) return;
    result.push(item);
  }
  return Object.freeze(result);
}

function readyBody(bodyId: string, display: Record<string, unknown>): KernelRenderCacheV2 | undefined {
  const placement = clonePlacement(display.placement);
  const positions = cloneTuples(display.positions);
  const normals = cloneTuples(display.normals);
  const edges = cloneTuples(display.edges);
  if (!placement || !positions?.length || !normals || normals.length !== positions.length || !edges) return;
  const indices = cloneVector(display.indices, (i): i is number => counter(i) && i < positions.length);
  const triangleFaceIds = cloneVector(display.triangleFaceIds, identity);
  const edgeSegmentIds = cloneVector(display.edgeSegmentIds, identity);
  if (!indices?.length || !triangleFaceIds || indices.length !== triangleFaceIds.length * 3 ||
      !edgeSegmentIds || edges.length !== edgeSegmentIds.length * 2) return;
  return Object.freeze({bodyId, placement, positions, normals, indices, edges, triangleFaceIds, edgeSegmentIds});
}

/** Validate a derived body display without inventing document authority. */
export function projectKernelBodyDisplayV2(bodyId:string, display:unknown):KernelRenderCacheV2|undefined {
  return identity(bodyId)&&record(display)&&display.kind==="body"&&display.status==="ready"?readyBody(bodyId,display):undefined;
}

function exactFields(value: unknown, keys: readonly string[]): value is Record<string, unknown> {
  return record(value) && Object.keys(value).length === keys.length &&
    keys.every(key => Object.prototype.hasOwnProperty.call(value,key));
}

function readyCurve(entityId: string, display: Record<string, unknown>): KernelCurveRenderCacheV2 | undefined {
  const representation=display.representation;
  if (!exactFields(display,["kind","status","representation","placement","positions"]) ||
      (representation!=="line"&&representation!=="nurbs_polyline"&&representation!=="conic_polyline") || !Array.isArray(display.positions)) return;
  if (representation==="line" ? display.positions.length!==2 :
      display.positions.length<2 || display.positions.length>32769) return;
  const raw=display.placement, axes=["origin","x_axis","y_axis","normal"] as const;
  if (!exactFields(raw,axes) || !axes.every(axis=>exactFields(raw[axis],["x","y","z"]))) return;
  const placement=clonePlacement(raw), positions=cloneTuples(display.positions);
  if (!placement || !positions) return;
  const {x_axis:x,y_axis:y,normal:z}=placement, [start,end]=positions;
  // Rust anchors at the exact world start and uses world-aligned axes. Keep
  // the local Float64 offset; check (but do not publish) the Float32 cast.
  if (x.x!==1 || x.y!==0 || x.z!==0 || y.x!==0 || y.y!==1 || y.z!==0 ||
      z.x!==0 || z.y!==0 || z.z!==1 || start.some(n=>n!==0)) return;
  let previous=start;
  for (const point of positions.slice(1)) {
    const packed=point.map(Math.fround);
    if (packed.some(n=>!Number.isFinite(n)) || packed.every((n,i)=>n===Math.fround(previous[i]))) return;
    previous=point;
  }
  return representation==="line"
    ? Object.freeze({entityId,representation,placement,positions:Object.freeze([start,end] as const)})
    : Object.freeze({entityId,representation,placement,positions});
}

function readyPoint(entityId:string,display:Record<string,unknown>):KernelPointCacheV2|undefined {
  if(!exactFields(display,["kind","status","point"])||!exactFields(display.point,["x","y","z"]))return;
  const point=cloneXyz(display.point);return point&&Object.freeze({entityId,point});
}

function projectNativeDocumentGraphV2(raw:unknown):ProjectedNativeGraphV2|undefined {
  const graph=readKernelDocumentGraphV2(raw);
  if(graph?.status!=="ready")return graph;
  const views: Array<{objectId:string;cache:KernelRenderCacheV2|KernelCurveRenderCacheV2|KernelPointCacheV2}>=[];
  for(const {objectId,view} of graph.definitionViews){
    if(!record(view)||!identity(view.entityId)||!record(view.display))return Object.freeze({status:"unavailable",code:"invalidDocumentGraphDisplay"});
    const d=view.display;
    if(d.status==="unavailable")continue;
    const cache=d.status==="ready"&&(d.kind==="body"?readyBody(view.entityId,d):d.kind==="curve"?readyCurve(view.entityId,d):d.kind==="point"?readyPoint(view.entityId,d):undefined);
    if(!cache)return Object.freeze({status:"unavailable",code:"invalidDocumentGraphDisplay"});
    views.push(Object.freeze({objectId,cache}));
  }
  return Object.freeze({...graph,definitionViews:Object.freeze(views)});
}
/** For a correlated, full committed read only: do not pass targeted or preview reads,
 * which Rust v2 does not distinguish on the reply envelope. Coordinates stay body-local
 * and the renderer applies placement once. This snapshot owns no authoring geometry. */
export function projectKernelReadReplyV2(reply: unknown, current: KernelReadLeaseV2): KernelReadProjectionV2 | undefined {
  if (!record(reply) || reply.ok !== true || reply.protocolVersion !== 2 ||
      !identity(reply.documentId) || reply.documentId !== current.documentId ||
      !counter(reply.revision) || reply.revision !== current.revision) return;
  const {result, revision, documentId} = reply;
  if (!record(result) || result.op !== "read" || !Array.isArray(result.views) ||
      !counter(result.undoDepth) || !counter(result.redoDepth)) return;
  const caches: KernelRenderCacheV2[] = [];
  const pointCaches: KernelPointCacheV2[]=[];
  const curveCaches: KernelCurveRenderCacheV2[] = [];
  const unavailable: KernelUnavailableDisplayV2[] = [];
  const seen = new Set<string>();
  for (const view of result.views) {
    if (!record(view) || !identity(view.entityId) || seen.has(view.entityId) || !record(view.display)) return;
    const {display, entityId} = view;
    seen.add(entityId);
    if (display.kind === "body" && display.status === "ready") {
      const cache = readyBody(entityId, display);
      if (!cache) return;
      caches.push(cache);
    } else if(display.kind==="point" && display.status==="ready") {
      const cache=readyPoint(entityId,display);
      if(!cache)return;
      pointCaches.push(cache);
    } else if (display.kind === "curve" && display.status === "ready") {
      const cache = readyCurve(entityId, display);
      if (!cache) return;
      curveCaches.push(cache);
    } else if ((display.kind === "body" || display.kind === "curve") && display.status === "unavailable" &&
        identity(display.code) && (display.message === undefined || typeof display.message === "string")) {
      const {kind, code, message} = display;
      unavailable.push(Object.freeze({entityId, kind, code, ...(message === undefined ? {} : {message})}));
    } else {
      return;
    }
  }
  const documentGraph=projectNativeDocumentGraphV2(result.documentGraph);
  return Object.freeze({documentId, revision, undoDepth: result.undoDepth, redoDepth: result.redoDepth,
    ...(documentGraph?{documentGraph}:{}),
    caches: Object.freeze(caches), unavailable: Object.freeze(unavailable),
    ...(pointCaches.length?{pointCaches:Object.freeze(pointCaches)}:{}),
    ...(curveCaches.length ? {curveCaches:Object.freeze(curveCaches)} : {})});
}

/** A renderer may pick only an ordinal of a cache from the current committed snapshot. */
export function kernelDisplayPickV2(
  view: KernelReadProjectionV2 | undefined,
  cache: KernelRenderCacheV2,
  kind: "face" | "edge",
  index: number,
  current: KernelReadLeaseV2,
): KernelDisplayPickV2 | undefined {
  if (!view || view.documentId !== current.documentId || view.revision !== current.revision ||
      !view.caches.includes(cache) || !counter(index)) return;
  const id = (kind === "face" ? cache.triangleFaceIds : cache.edgeSegmentIds)[index];
  if (!id) return;
  return Object.freeze({bodyId: cache.bodyId, kind, id, documentId: view.documentId, revision: view.revision});
}
