type Sized = Readonly<{length:number}>;
type Tessellation = Readonly<{indices?:Sized;positions?:Sized}>;
type OrdinaryMesh = Tessellation&Readonly<{id?:string}>;
type OrdinaryCurve = Readonly<{id?:string}>;
type LegacyRead = Readonly<{caches:readonly (Tessellation&Readonly<{shellId:string}>)[]}>;
type ExactRead = Readonly<{
  caches:readonly (Tessellation&Readonly<{bodyId:string}>)[];
  unavailable:readonly Readonly<{entityId:string}>[];
  curveCaches?:readonly (Tessellation&Readonly<{entityId:string}>)[];
}>;

/** Presentation only. Read the same committed snapshots as the viewport;
 * do not count preview buffers, individual faces, or wire segments as objects. */
export function viewportHudStats(
  meshes:readonly OrdinaryMesh[], curves:readonly OrdinaryCurve[],
  legacy?:LegacyRead, exact?:ExactRead, references?:readonly Readonly<{visible:boolean}>[],
) {
  let triangleCount=0, vertexCount=0;
  const measure=(mesh:Tessellation)=>{
    triangleCount+=Math.floor((mesh.indices?.length??0)/3);
    vertexCount+=mesh.positions?.length??0;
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
  for(const body of legacy?.caches??[])resident(body.shellId,body);
  for(const item of exact?.unavailable??[])owned.add(item.entityId);
  let objectCount=owned.size;
  for(const mesh of meshes) {
    if(mesh.id&&owned.has(mesh.id))continue;
    objectCount++;
    measure(mesh);
  }
  for(const curve of curves)if(!curve.id||!owned.has(curve.id))objectCount++;
  return {objectCount,triangleCount,vertexCount,
    showEmpty:objectCount===0&&!references?.some(image=>image.visible)};
}
