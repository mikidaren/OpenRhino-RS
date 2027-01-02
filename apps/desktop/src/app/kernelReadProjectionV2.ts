import {patchKernelDocumentGraphV2,readKernelDocumentGraphV2,type KernelDocumentGraphDisplayV2} from "./kernelDocumentGraphV2";
type Tuple = readonly [number, number, number];
type Xyz = Readonly<{x: number; y: number; z: number}>;

export type KernelReadLeaseV2 = Readonly<{documentId: string; revision: number}>;
export type KernelDisplayPlacementV2 = Readonly<{origin: Xyz; x_axis: Xyz; y_axis: Xyz; normal: Xyz}>;
export type NativeBodySelectionV2=Readonly<{kind:"surface"|"polysurface"|"subd";faceCount:number}>;
export type NativeCurveSelectionV2=Readonly<{kind:"line"|"polyline"|"nurbs"|"arc"|"circle"|"ellipse";closed:boolean}>;
export type KernelRenderCacheV2 = Readonly<{
  bodyId: string;
  nativeSelection?:NativeBodySelectionV2;
  planarSheet?:boolean;
  planarSheetNormal?:Tuple;
  openShell?:boolean;
  insertFaceIds?:readonly string[];
  panelFaceIds?:readonly string[];
  rimQuadrants?: readonly Tuple[];
  bodyClass?:"subd";
  subdFlat?:boolean;
  subdCage?:Readonly<{vertexCount:number;faceCount:number;edgeCount:number}>;
  /** Visible native control-vertex correspondence (limit in smooth mode,
   * cage in flat mode); authoring and native snaps still use topologyVertices. */
  subdLimitVertices?: readonly Readonly<{id:string;position:Tuple}>[];
  topologyVertices?: readonly Readonly<{id:string;position:Tuple}>[];
  topologyEdgeSnaps?: readonly Readonly<{id:string;start:string;end:string;midpoint:Tuple}>[];
  placement: KernelDisplayPlacementV2;
  positions: readonly Tuple[];
  normals: readonly Tuple[];
  indices: readonly number[];
  edges: readonly Tuple[];
  triangleFaceIds: readonly string[];
  edgeSegmentIds: readonly string[];
}>;
/** Presentation of a native point; never authoring geometry or a body-pick target. */
export type KernelPointCacheV2 = Readonly<{entityId:string;point:Xyz}>;
export type KernelLineRenderCacheV2 = Readonly<{
  entityId: string;
  representation: "line";
  nativeSelection?:NativeCurveSelectionV2;
  placement: KernelDisplayPlacementV2;
  positions: readonly [Tuple, Tuple];
}>;
/** Rust-derived tessellation of one rational curve, never its control net. */
export type KernelCurveRenderCacheV2 = KernelLineRenderCacheV2 | Readonly<{
  entityId: string;
  representation: "nurbs_polyline" | "conic_polyline";
  nativeSelection?:NativeCurveSelectionV2;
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
export type KernelDisplayPickV2 = KernelReadLeaseV2 & Readonly<{bodyId: string; kind: "face" | "edge" | "vertex"; id: string}>;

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

function nativeVertices(value:unknown):KernelRenderCacheV2["topologyVertices"] {
  if(!Array.isArray(value))return;
  const ids=new Set<string>(),rows=[];
  for(const row of value){
    if(!record(row)||!identity(row.id)||ids.has(row.id))return;
    const position=cloneTuples([row.position])?.[0];
    if(!position)return;
    ids.add(row.id);rows.push(Object.freeze({id:row.id,position}));
  }
  return Object.freeze(rows);
}

function nativeEdgeSnaps(value:unknown,vertices:KernelRenderCacheV2["topologyVertices"]):KernelRenderCacheV2["topologyEdgeSnaps"] {
  if(!Array.isArray(value)||!vertices)return;
  const ids=new Set<string>(),vertexIds=new Set(vertices.map(v=>v.id)),rows=[];
  for(const row of value){
    if(!record(row)||!identity(row.id)||ids.has(row.id)||!identity(row.start)||!identity(row.end)||
       !vertexIds.has(row.start)||!vertexIds.has(row.end))return;
    const midpoint=cloneTuples([row.midpoint])?.[0];
    if(!midpoint)return;
    ids.add(row.id);rows.push(Object.freeze({id:row.id,start:row.start,end:row.end,midpoint}));
  }
  return Object.freeze(rows);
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
  const rimQuadrants=cloneTuples(display.rimQuadrants);
  const topologyVertices=nativeVertices(display.topologyVertices);
  const topologyEdgeSnaps=nativeEdgeSnaps(display.topologyEdgeSnaps,topologyVertices);
  let subd:Pick<KernelRenderCacheV2,"bodyClass"|"subdFlat"|"subdCage"|"subdLimitVertices">={};
  if(display.bodyClass==="subd"){
    const cage=display.subdCage;
    if(typeof display.subdFlat!=="boolean"||!record(cage)||!counter(cage.vertexCount)||!counter(cage.faceCount)||!counter(cage.edgeCount)||
      !cage.vertexCount||!cage.faceCount||!cage.edgeCount||topologyVertices?.length!==cage.vertexCount)return;
    const limits=nativeVertices(display.subdLimitVertices);
    // Old native receipts can still be displayed. Invalid optional visual
    // correspondence cannot authorize a different control vertex ID.
    const nativeLimits=limits?.length===topologyVertices.length&&limits.every((v,i)=>v.id===topologyVertices[i]!.id)?limits:undefined;
    subd={bodyClass:"subd",subdFlat:display.subdFlat,subdCage:Object.freeze({vertexCount:cage.vertexCount,faceCount:cage.faceCount,edgeCount:cage.edgeCount}),
      ...(nativeLimits?{subdLimitVertices:nativeLimits}:{})};
  }
  const panelFaceIds=cloneVector(display.panelFaceIds,identity);
  const insertFaceIds=cloneVector(display.insertFaceIds,identity);
  const sheetNormal=display.planarSheet===true?cloneTuples([display.planarSheetNormal])?.[0]:undefined;
  const planarSheetNormal=sheetNormal&&Math.abs(Math.hypot(...sheetNormal)-1)<1e-8?sheetNormal:undefined;
  return Object.freeze({bodyId,...subd,...(panelFaceIds?.length?{panelFaceIds}:{}),...(rimQuadrants?.length?{rimQuadrants}:{}),...(insertFaceIds?.length?{insertFaceIds}:{}),...(topologyVertices?{topologyVertices}:{}),...(topologyEdgeSnaps?{topologyEdgeSnaps}:{}), placement, positions, normals, indices, edges, triangleFaceIds, edgeSegmentIds,...(planarSheetNormal?{planarSheetNormal}:{}),...(display.openShell===true?{openShell:true}:{}),...(typeof display.planarSheet==="boolean"?{planarSheet:display.planarSheet}:{})});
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

/** Validate a native derived preview without manufacturing a session read. */
export function projectKernelCurveDisplayV2(id:string,display:unknown):KernelCurveRenderCacheV2|undefined {
  return identity(id)&&record(display)&&display.kind==="curve"&&display.status==="ready"?readyCurve(id,display):undefined;
}
export function projectKernelPointDisplayV2(id:string,display:unknown):KernelPointCacheV2|undefined {
  return identity(id)&&record(display)&&display.kind==="point"&&display.status==="ready"?readyPoint(id,display):undefined;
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
const deltaCapable = new WeakSet<KernelReadProjectionV2>();
const graphPatchCapable = new WeakSet<object>();
export const kernelReadProjectionSupportsGraphPatchV2 = (view:unknown):boolean => record(view)&&graphPatchCapable.has(view)&&record(view.documentGraph)&&view.documentGraph.status==="ready";
export const hasKernelReadGraphPatchV2 = (reply:unknown):boolean => record(reply)&&record(reply.result)&&"documentGraphPatch" in reply.result;

/** Only a projection of a full, explicitly capable reply (or its descendants)
 * can seed an incremental read. Projected caches, not raw wire arrays, are reused. */
export const kernelReadProjectionSupportsDeltaV2 = (view:KernelReadProjectionV2):boolean => deltaCapable.has(view);

export function hasKernelReadDeltaFieldsV2(reply:unknown):boolean {
  return record(reply) && record(reply.result) &&
    ("baseRevision" in reply.result || "removedEntityIds" in reply.result || "documentGraphPatch" in reply.result);
}

function readResult(reply:unknown,current:KernelReadLeaseV2) {
  if (!record(reply) || reply.ok !== true || reply.protocolVersion !== 2 ||
      !identity(reply.documentId) || reply.documentId !== current.documentId ||
      !counter(reply.revision) || reply.revision !== current.revision) return;
  const {result} = reply;
  if (!record(result) || result.op !== "read" || !Array.isArray(result.views) ||
      !counter(result.undoDepth) || !counter(result.redoDepth)) return;
  return result as Record<string,unknown>&{views:unknown[];undoDepth:number;redoDepth:number};
}

/** Optional exact native classification, deliberately separate from the
 * tessellated display structure. No inference from sample counts or seams. */
function bodySelection(raw:unknown,cache:KernelRenderCacheV2):NativeBodySelectionV2|undefined{
  if(!exactFields(raw,["kind","faceCount"])||!counter(raw.faceCount)||!raw.faceCount)return;
  const kind=raw.kind,count=raw.faceCount;
  if(cache.bodyClass==="subd"?kind!=="subd":kind!==(count===1?"surface":"polysurface"))return;
  if(kind!=="surface"&&kind!=="polysurface"&&kind!=="subd")return;
  return Object.freeze({kind,faceCount:count});
}
function curveSelection(raw:unknown,cache:KernelCurveRenderCacheV2):NativeCurveSelectionV2|undefined{
  if(!exactFields(raw,["kind","closed"])||typeof raw.closed!=="boolean")return;
  const kind=raw.kind,closed=raw.closed;
  if(kind!=="line"&&kind!=="polyline"&&kind!=="nurbs"&&kind!=="arc"&&kind!=="circle"&&kind!=="ellipse")return;
  if(cache.representation==="line"?(kind!=="line"||closed):cache.representation==="conic_polyline"?
    (kind!=="arc"&&kind!=="circle"&&kind!=="ellipse"||(kind==="circle"||kind==="ellipse")&&!closed):
    kind!=="polyline"&&kind!=="nurbs")return;
  return Object.freeze({kind,closed});
}

function readViews(views:readonly unknown[], seen:Set<string>) {
  const caches: KernelRenderCacheV2[] = [];
  const pointCaches: KernelPointCacheV2[]=[];
  const curveCaches: KernelCurveRenderCacheV2[] = [];
  const unavailable: KernelUnavailableDisplayV2[] = [];
  for (const view of views) {
    if (!record(view) || !identity(view.entityId) || seen.has(view.entityId) || !record(view.display)) return;
    const {display, entityId} = view;
    seen.add(entityId);
    if (display.kind === "body" && display.status === "ready") {
      const cache = readyBody(entityId, display);
      if (!cache) return;
      const nativeSelection=bodySelection(view.nativeSelection,cache);
      if(view.nativeSelection!==undefined&&!nativeSelection)return;
      caches.push(nativeSelection?Object.freeze({...cache,nativeSelection}):cache);
    } else if(display.kind==="point" && display.status==="ready") {
      const cache=readyPoint(entityId,display);
      if(!cache)return;
      pointCaches.push(cache);
    } else if (display.kind === "curve" && display.status === "ready") {
      const cache = readyCurve(entityId, display);
      if (!cache) return;
      const nativeSelection=curveSelection(view.nativeSelection,cache);
      if(view.nativeSelection!==undefined&&!nativeSelection)return;
      curveCaches.push(nativeSelection?Object.freeze({...cache,nativeSelection}):cache);
    } else if ((display.kind === "body" || display.kind === "curve") && display.status === "unavailable" &&
        identity(display.code) && (display.message === undefined || typeof display.message === "string")) {
      const {kind, code, message} = display;
      unavailable.push(Object.freeze({entityId, kind, code, ...(message === undefined ? {} : {message})}));
    } else {
      return;
    }
  }
  return {caches,curveCaches,pointCaches,unavailable};
}

type ReadViews = {
  caches:readonly KernelRenderCacheV2[];
  curveCaches?:readonly KernelCurveRenderCacheV2[];
  pointCaches?:readonly KernelPointCacheV2[];
  unavailable:readonly KernelUnavailableDisplayV2[];
};
function snapshot(current:KernelReadLeaseV2, undoDepth:number, redoDepth:number, views:ReadViews,
  documentGraph:ProjectedNativeGraphV2|undefined, supportsDelta:boolean, supportsGraphPatch=false):KernelReadProjectionV2 {
  const {documentId,revision}=current, {caches,curveCaches,pointCaches,unavailable}=views;
  const view=Object.freeze({documentId,revision,undoDepth,redoDepth,
    ...(documentGraph?{documentGraph}:{}),caches:Object.freeze(caches),unavailable:Object.freeze(unavailable),
    ...(pointCaches?.length?{pointCaches:Object.freeze(pointCaches)}:{}),
    ...(curveCaches?.length?{curveCaches:Object.freeze(curveCaches)}:{})});
  if(supportsDelta)deltaCapable.add(view);
  if(supportsDelta&&supportsGraphPatch)graphPatchCapable.add(view);
  return view;
}

/** For a correlated, full committed read only: do not pass targeted or preview reads
 * as a committed snapshot. Coordinates stay body-local and the renderer applies
 * placement once. This snapshot owns no authoring geometry. */
export function projectKernelReadReplyV2(reply:unknown,current:KernelReadLeaseV2):KernelReadProjectionV2|undefined {
  const result=readResult(reply,current);
  if(!result||hasKernelReadDeltaFieldsV2(reply))return;
  const views=readViews(result.views,new Set());
  if(!views)return;
  return snapshot(current,result.undoDepth,result.redoDepth,views,
    projectNativeDocumentGraphV2(result.documentGraph),result.supportsDelta===true,result.graphPatchVersion===1);
}

/** Detached staged display only. It is never a committed delta base. */
export function projectKernelStagedReadV2(reply:unknown,current:KernelReadProjectionV2):KernelReadProjectionV2|undefined {
  const result=readResult(reply,current);
  if(!result||hasKernelReadDeltaFieldsV2(reply)||result.undoDepth!==current.undoDepth||result.redoDepth!==current.redoDepth)return;
  const views=readViews(result.views,new Set());if(!views)return;
  return snapshot(current,current.undoDepth,current.redoDepth,views,projectNativeDocumentGraphV2(result.documentGraph),false);
}

/** Complete committed metadata, independent of the displayed page subset.
 * The first progressive client supports loose roots only; existing full read
 * remains the path for nested definitions, uncertain graph, or old kernels. */
export type NativeDisplayIndexV2=Readonly<{lease:KernelReadLeaseV2;undoDepth:number;redoDepth:number;
  roots:readonly Readonly<{entityId:string;kind:"body"|"curve"|"point";bounds:Readonly<{min:Tuple;max:Tuple}>|null}>[];
  documentGraph?:ProjectedNativeGraphV2}>;
function pinnedDisplayResult(reply:unknown,lease:KernelReadLeaseV2,op:string){
  if(!record(reply)||reply.ok!==true||reply.protocolVersion!==2||reply.documentId!==lease.documentId||reply.revision!==lease.revision)return;
  if(!record(reply.result)||reply.result.op!==op)return;
  return reply.result;
}
export function projectNativeDisplayIndexV2(reply:unknown,lease:KernelReadLeaseV2):NativeDisplayIndexV2|undefined{
  const result=pinnedDisplayResult(reply,lease,"read_display_index");
  if(!result||!Array.isArray(result.roots)||!Array.isArray(result.definitionMembers)||result.definitionMembers.length||
    result.rootBoundsFrame!=="session_world_metres"||!counter(result.undoDepth)||!counter(result.redoDepth))return;
  const seen=new Set<string>(),roots:NativeDisplayIndexV2["roots"][number][]=[];
  for(const row of result.roots){
    if(!record(row)||!identity(row.entityId)||seen.has(row.entityId)||!['body','curve','point'].includes(String(row.kind)))return;
    let bounds:NativeDisplayIndexV2["roots"][number]["bounds"]=null;
    if(row.bounds!==null){
      if(!record(row.bounds))return;const values=cloneTuples([row.bounds.min,row.bounds.max]);
      if(!values||values.length!==2||values[0].some((v,i)=>v>values[1][i]))return;
      bounds=Object.freeze({min:values[0],max:values[1]});
    }
    seen.add(row.entityId);roots.push(Object.freeze({entityId:row.entityId,kind:row.kind as "body"|"curve"|"point",bounds}));
  }
  let documentGraph:ProjectedNativeGraphV2|undefined;
  if(result.documentGraph!==undefined){
    const graph=result.documentGraph;
    if(!record(graph)||!Array.isArray(graph.definitions)||graph.definitions.length||!Array.isArray(graph.instances)||graph.instances.length)return;
    documentGraph=projectNativeDocumentGraphV2({...graph,definitionViews:[]});
    if(documentGraph?.status!=="ready"||documentGraph.objects.some(object=>!seen.has(object.entityId)))return;
  }
  return Object.freeze({lease,undoDepth:result.undoDepth,redoDepth:result.redoDepth,roots:Object.freeze(roots),...(documentGraph?{documentGraph}:{})});
}

// A detached view cannot be mistaken for the full controller's candidate.
export type NativeDisplayPreviewFrameV2=Readonly<{projection:KernelReadProjectionV2}>;
export function createNativeDisplayPagesV2(index:NativeDisplayIndexV2){
  const roots=new Map(index.roots.map(row=>[row.entityId,row])),retained=new Map<string,ReadViews>();
  const order=index.roots.map(row=>row.entityId);
  function accept(reply:unknown,requested:readonly string[]):boolean{
    const result=pinnedDisplayResult(reply,index.lease,"read_display_page");
    if(!result||result.undoDepth!==index.undoDepth||result.redoDepth!==index.redoDepth||!Array.isArray(result.views)||
      !Array.isArray(result.definitionViews)||result.definitionViews.length||result.views.length!==requested.length)return false;
    const expected=new Set(requested),staged=new Map<string,ReadViews>();
    if(expected.size!==requested.length)return false;
    for(const row of result.views){
      if(!record(row)||!identity(row.entityId)||!expected.delete(row.entityId)||retained.has(row.entityId)||
        !record(row.display)||row.display.kind!==roots.get(row.entityId)?.kind)return false;
      const parsed=readViews([row],new Set());if(!parsed)return false;staged.set(row.entityId,parsed);
    }
    if(expected.size)return false;for(const [id,parsed] of staged)retained.set(id,parsed);return true;
  }
  function projection(ids:readonly string[]){
    const parts=ids.map(id=>retained.get(id));if(parts.some(p=>!p))return;
    const rows=parts as ReadViews[];
    return snapshot(index.lease,index.undoDepth,index.redoDepth,{caches:rows.flatMap(r=>r.caches),
      pointCaches:rows.flatMap(r=>r.pointCaches??[]),curveCaches:rows.flatMap(r=>r.curveCaches??[]),
      unavailable:rows.flatMap(r=>r.unavailable)},index.documentGraph,false);
  }
  return {accept,loaded:()=>retained.size,remaining:()=>order.filter(id=>!retained.has(id)),
    wanted:(ids:readonly string[])=>{const wanted=new Set(ids);if(ids.some(id=>!roots.has(id)))return;return order.filter(id=>wanted.has(id)||roots.get(id)?.bounds===null);},
    missing:(ids:readonly string[])=>ids.filter(id=>!retained.has(id)),
    preview:(ids:readonly string[]):NativeDisplayPreviewFrameV2|undefined=>{const view=projection(ids);return view?Object.freeze({projection:view}):undefined;},
    complete:()=>retained.size===order.length?projection(order):undefined};
}

const byBodyId=(x:KernelRenderCacheV2)=>x.bodyId;
const byEntityId=(x:KernelCurveRenderCacheV2|KernelPointCacheV2|KernelUnavailableDisplayV2)=>x.entityId;
// Rust EntityIdV2 is an ordered UTF-8 String. Compare Unicode scalar values
// rather than locale collation or JS UTF-16 order for the uncommon astral ID.
function compareEntityIds(a:string,b:string):number {
  for(let i=0;i<Math.min(a.length,b.length);){
    const x=a.codePointAt(i)!, y=b.codePointAt(i)!;
    if(x!==y)return x-y;
    i+=x>0xffff?2:1;
  }
  return a.length-b.length;
}

function mergeViews<T>(previous:readonly T[], changed:readonly T[], dirty:Set<string>, id:(value:T)=>string):readonly T[] {
  const retain=(row:T)=>!dirty.has(id(row));
  const retained=previous.every(retain)?previous:previous.filter(retain);
  return changed.length?retained.concat(changed).sort((a,b)=>compareEntityIds(id(a),id(b))):retained;
}

/** A correlated whole-document delta must name the exact retained base; never
 * reinterpret an invalid delta as a full read or publish only its dirty views. */
export function projectKernelReadDeltaV2(
  reply:unknown,current:KernelReadLeaseV2,base:KernelReadProjectionV2,
):KernelReadProjectionV2|undefined {
  const result=readResult(reply,current);
  if(!result||!deltaCapable.has(base)||base.documentId!==current.documentId||
      result.baseRevision!==base.revision||base.revision>current.revision||!Array.isArray(result.removedEntityIds))return;
  const dirty=new Set<string>();
  for(const id of result.removedEntityIds){
    if(!identity(id)||dirty.has(id))return;
    dirty.add(id);
  }
  if(base.revision===current.revision){
    if(dirty.size||result.views.length||"documentGraph" in result||"documentGraphPatch" in result||
        result.undoDepth!==base.undoDepth||result.redoDepth!==base.redoDepth)return;
    return base;
  }
  const changed=readViews(result.views,dirty);
  if(!changed)return;
  const views:ReadViews={
    caches:mergeViews(base.caches,changed.caches,dirty,byBodyId),
    curveCaches:mergeViews(base.curveCaches??[],changed.curveCaches,dirty,byEntityId),
    pointCaches:mergeViews(base.pointCaches??[],changed.pointCaches,dirty,byEntityId),
    unavailable:mergeViews(base.unavailable,changed.unavailable,dirty,byEntityId),
  };
  let documentGraph=base.documentGraph;
  if("documentGraphPatch" in result){
    if("documentGraph" in result||!graphPatchCapable.has(base)||documentGraph?.status!=="ready")return;
    documentGraph=patchKernelDocumentGraphV2(documentGraph,result.documentGraphPatch);
    if(!documentGraph)return;
  } else if("documentGraph" in result){
    const raw=result.documentGraph;
    if(raw===null)documentGraph=undefined;
    else {
      if(!record(raw))return;
      documentGraph=projectNativeDocumentGraphV2(raw);
      if(!documentGraph||raw.status!==documentGraph.status||
          (raw.status==="unavailable"&&documentGraph.status==="unavailable"&&raw.code!==documentGraph.code))return;
    }
  }
  if(documentGraph?.status==="ready"&&(dirty.size||documentGraph!==base.documentGraph)){
    const entityIds=new Set([
      ...views.caches.map(byBodyId),...(views.curveCaches??[]).map(byEntityId),
      ...(views.pointCaches??[]).map(byEntityId),...views.unavailable.map(byEntityId),
    ]);
    if(documentGraph.objects.some(o=>o.owner.kind==="model"&&!entityIds.has(o.entityId)))return;
  }
  return snapshot(current,result.undoDepth,result.redoDepth,views,documentGraph,true,graphPatchCapable.has(base));
}

/** A renderer may pick only an ordinal of a cache from the current committed snapshot. */
export function kernelDisplayPickV2(
  view: KernelReadProjectionV2 | undefined,
  cache: KernelRenderCacheV2,
  kind: KernelDisplayPickV2["kind"],
  index: number,
  current: KernelReadLeaseV2,
): KernelDisplayPickV2 | undefined {
  if (!view || view.documentId !== current.documentId || view.revision !== current.revision ||
      !view.caches.includes(cache) || !counter(index)) return;
  const id = kind === "vertex" ? cache.topologyVertices?.[index]?.id : (kind === "face" ? cache.triangleFaceIds : cache.edgeSegmentIds)[index];
  if (!id) return;
  return Object.freeze({bodyId: cache.bodyId, kind, id, documentId: view.documentId, revision: view.revision});
}
