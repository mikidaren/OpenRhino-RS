import type {BlueprintPreviewVisual} from "../types/blueprintPreviewVisual";
type Sized = Readonly<{length:number}>;
type Tessellation = Readonly<{indices?:Sized;positions?:Sized;point?:unknown}>;
type GraphRead = Readonly<{status:"ready";objects:readonly Readonly<{id:string;entityId:string;owner:{kind:string}}> [];instances:readonly Readonly<{id:string;definition:string;owner:{kind:string}}> [];definitions:readonly Readonly<{id:string;members:readonly string[]}>[];definitionViews:readonly Readonly<{objectId:string;cache:Tessellation}>[]}>;
type OrdinaryMesh = Tessellation&Readonly<{id?:string}>;
type OrdinaryCurve = Readonly<{id?:string}>;
type LegacyRead = Readonly<{caches:readonly (Tessellation&Readonly<{shellId:string}>)[]}>;
type ExactRead = Readonly<{
  caches:readonly (Tessellation&Readonly<{bodyId:string}>)[];
  unavailable:readonly Readonly<{entityId:string}>[];
  curveCaches?:readonly (Tessellation&Readonly<{entityId:string}>)[];
  pointCaches?:readonly (Tessellation&Readonly<{entityId:string}>)[];
  documentGraph?:GraphRead|Readonly<{status:"unavailable"}>;
}>;

/** Presentation only. Read the same committed snapshots as the viewport;
 * do not count preview buffers, individual faces, or wire segments as objects. */
export function viewportHudStats(
  meshes:readonly OrdinaryMesh[], curves:readonly OrdinaryCurve[],
  legacy?:LegacyRead, exact?:ExactRead, references?:readonly Readonly<{visible:boolean}>[],hasNativePreview=false,
  blueprintVisuals?:readonly BlueprintPreviewVisual[],
) {
  let triangleCount=0, vertexCount=0;
  const measure=(mesh:Tessellation)=>{
    triangleCount+=Math.floor((mesh.indices?.length??0)/3);
    vertexCount+=mesh.positions?.length??(mesh.point!==undefined?1:0);
  };
  const owned=new Set<string>();
  const resident=(id:string,mesh:Tessellation)=>{
    if(owned.has(id))return;
    owned.add(id);
    measure(mesh);
  };
  // If a handoff briefly exposes both projections, prefer the v2 display
  // for overlapping IDs. A diagnostic is an entity, not a tessellation.
  for(const body of exact?.caches??[])resident(body.bodyId,body);
  for(const curve of exact?.curveCaches??[])resident(curve.entityId,curve);
  for(const point of exact?.pointCaches??[])resident(point.entityId,point);
  for(const body of legacy?.caches??[])resident(body.shellId,body);
  for(const item of exact?.unavailable??[])owned.add(item.entityId);
  // Definition members are not independent root objects. Count actual native
  // model-owned rows and each model-owned Block instance once. For tessellation
  // statistics, sum its actual displayed definition caches per occurrence.
  const graph=exact?.documentGraph;
  if(graph?.status==="ready"){
    for(const row of graph.objects)if(row.owner.kind==="model")owned.add(row.entityId);
    const defs=new Map(graph.definitions.map(d=>[d.id,d.members]));
    const instances=new Map(graph.instances.map(i=>[i.id,i]));
    const views=new Map(graph.definitionViews.map(v=>[v.objectId,v.cache]));
    const memo=new Map<string,[number,number]>(),active=new Set<string>();
    const sum=(id:string):[number,number]=>{
      const cached=memo.get(id);if(cached)return cached;
      if(active.has(id))return [0,0];active.add(id);
      let triangles=0,vertices=0;
      for(const member of defs.get(id)??[]){
        const nested=instances.get(member),cache=views.get(member);
        if(nested){const [t,v]=sum(nested.definition);triangles+=t;vertices+=v;}
        else if(cache){triangles+=Math.floor((cache.indices?.length??0)/3);vertices+=cache.positions?.length??(cache.point!==undefined?1:0);}
      }
      active.delete(id);const result:[number,number]=[triangles,vertices];memo.set(id,result);return result;
    };
    for(const row of graph.instances)if(row.owner.kind==="model"){
      owned.add(row.id);const [t,v]=sum(row.definition);triangleCount+=t;vertexCount+=v;
    }
  }
  let objectCount=owned.size;
  for(const mesh of meshes) {
    if(mesh.id&&owned.has(mesh.id))continue;
    objectCount++;
    measure(mesh);
  }
  for(const curve of curves)if(!curve.id||!owned.has(curve.id))objectCount++;
  const hasBlueprintPreview=blueprintVisuals?.some(visual=>{
    switch(visual.kind){
      case "points": return visual.points.length>0;
      case "curve": return visual.positions.length>1;
      case "curves": return visual.curves.some(curve=>curve.positions.length>1);
      case "vectors": return visual.arrows.length>0;
      case "mesh": return visual.points.length>0&&(visual.triangles.length>0||visual.edges.length>0);
      case "topology": return visual.members.some(member=>member.items.some(item=>
        visual.topologyKind==="face"?item.indices.length>0:visual.topologyKind==="edge"?item.positions.length>1:item.positions.length>0));
    }
  });
  return {objectCount,triangleCount,vertexCount,
    showEmpty:objectCount===0&&!hasNativePreview&&!hasBlueprintPreview&&graph?.status!=="unavailable"&&!references?.some(image=>image.visible)};
}
