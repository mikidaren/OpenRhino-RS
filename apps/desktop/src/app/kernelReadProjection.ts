import type {CanonicalBody} from "../api/canonicalKernel";

type Tuple=readonly [number,number,number];
/** Successful full-state body projection from KernelSession. Buffers are local. */
export type KernelReadReply=Readonly<{
  protocolVersion:1;documentId:string;ok:true;revision:number;
  bodies:readonly {body:CanonicalBody;display:Readonly<{
    positions:readonly Tuple[];normals:readonly Tuple[];indices:readonly number[];
    edges:readonly Tuple[];triangleFaceIds:readonly string[];edgeSegmentIds:readonly string[];
    volume:number;
  }>}[];
}>;
export type KernelRenderCache=Readonly<{
  shellId:string;positions:readonly Tuple[];normals:readonly Tuple[];indices:readonly number[];
  edges:readonly Tuple[];triangleFaceIds:readonly string[];edgeSegmentIds:readonly string[];
}>;
export type KernelReadProjection=Readonly<{
  documentId:string;revision:number;caches:readonly KernelRenderCache[];
}>;
export type KernelDisplayPick=Readonly<{shellId:string;kind:"face"|"edge";id:string;documentId:string;revision:number}>;

const xyz=["x","y","z"] as const;
const columnNames=["origin","x_axis","y_axis","normal"] as const;
const finiteTuple=(p:unknown):p is Tuple=>Array.isArray(p)&&p.length===3&&Array.from(p).every(Number.isFinite);

/** View only. Clone and freeze detached buffers, leaving no entity/registry,
 * authoring callback or generic TriMesh edit object in the projection. */
export function projectKernelReadReply(reply:KernelReadReply,documentId:string):KernelReadProjection|undefined {
  if(!reply.ok||reply.protocolVersion!==1||reply.documentId!==documentId||
      !Number.isSafeInteger(reply.revision)||reply.revision<0||!Array.isArray(reply.bodies))return;
  const caches:KernelRenderCache[]=[],shells=new Set<string>();
  for(const {body,display:d} of (reply.bodies as KernelReadReply["bodies"])) {
    const shellId=body.shell.id,faces=new Set(body.shell.faces),edges=new Set(body.edges.map(e=>e.id));
    if(body.format!=="tomo.brep/1"||!shellId||shells.has(shellId)||
        !columnNames.every(k=>xyz.every(axis=>Number.isFinite(body.placement[k][axis])))||
        !d.positions.length||d.positions.length!==d.normals.length||!d.indices.length||
        d.indices.length!==d.triangleFaceIds.length*3||d.edges.length!==d.edgeSegmentIds.length*2||
        !Array.from(d.indices).every(i=>Number.isSafeInteger(i)&&i>=0&&i<d.positions.length)||
        !Array.from(d.triangleFaceIds).every(id=>faces.has(id))||
        !Array.from(d.edgeSegmentIds).every(id=>edges.has(id)))return;
    const {origin,x_axis,y_axis,normal}=body.placement;
    const transform=(rows:readonly Tuple[],asPoint:boolean):readonly Tuple[]|undefined=>{
      const result:Tuple[]=[];
      for(const row of rows) {
        if(!finiteTuple(row))return;
        const [x,y,z]=row;
        const mapped=xyz.map(k=>(asPoint?origin[k]:0)+x*x_axis[k]+y*y_axis[k]+z*normal[k]);
        if(!mapped.every(Number.isFinite))return;
        result.push(Object.freeze(mapped as [number,number,number]));
      }
      return Object.freeze(result);
    };
    const positions=transform(d.positions,true),normals=transform(d.normals,false),segments=transform(d.edges,true);
    if(!positions||!normals||!segments)return;
    caches.push(Object.freeze({shellId,positions,normals,edges:segments,indices:Object.freeze([...d.indices]),
      triangleFaceIds:Object.freeze([...d.triangleFaceIds]),edgeSegmentIds:Object.freeze([...d.edgeSegmentIds])}));
    shells.add(shellId);
  }
  return Object.freeze({documentId,revision:reply.revision,caches:Object.freeze(caches)});
}

/** Renderer supplies the hit cache object and raw ordinal, not a body ID or
 * coplanar-cluster index. Occlusion and layer editability remain renderer gates. */
export function kernelDisplayPick(view:KernelReadProjection|undefined,cache:KernelRenderCache,kind:"face"|"edge",index:number):KernelDisplayPick|undefined {
  if(!view?.caches.includes(cache)||!Number.isSafeInteger(index)||index<0)return;
  const id=(kind==="face"?cache.triangleFaceIds:cache.edgeSegmentIds)[index];
  return id?Object.freeze({shellId:cache.shellId,kind,id,documentId:view.documentId,revision:view.revision}):undefined;
}
