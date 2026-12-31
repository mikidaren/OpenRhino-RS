import * as T from "three";
import {nativeLodMemberRadiusV2,type NativeLodPairV2} from "./nativeDisplayLodV2";

type Resident=Readonly<{root:T.Group;surface:T.Mesh;wire:T.LineSegments}>;
type Row={resident:Resident;matrix:T.Matrix4;faces:T.BufferGeometry;edges:T.BufferGeometry};
type Tile={origin:T.Vector3;fill:T.MeshStandardMaterial;wire:T.LineBasicMaterial;rows:Row[];bytes:number};
type Prepared={tile:Tile;objects:[T.Mesh,T.LineSegments]|undefined;maxMemberRadius:number;bound?:T.Box3;attempted:boolean};
const TILE=16;
const MIN_BODIES=128;
const BUDGET=64*1024*1024;
const MAX_TILE_BYTES=4*1024*1024;
// Keep the original renderer if moving Float32 vertices to a common origin
// would change the scene by more than a micrometre.
const MAX_DRIFT=1e-6;
const attribute=(g:T.BufferGeometry,name:string)=>{
  const a=g.getAttribute(name);return a instanceof T.BufferAttribute&&a.itemSize===3&&!a.normalized?a:undefined;
};
const materialOpaque=(m:T.Material)=>m.visible&&!m.transparent&&m.opacity===1&&m.colorWrite&&m.depthTest&&m.depthWrite&&
  !m.vertexColors&&!m.clippingPlanes?.length;
const geometryWhole=(g:T.BufferGeometry)=>g.drawRange.start===0&&g.drawRange.count===Infinity&&!g.morphAttributes.position?.length;
const staticChild=(o:T.Object3D)=>o.visible&&o.matrix.equals(identity)&&o.layers.mask===1&&o.renderOrder===0&&o.frustumCulled;
const identity=new T.Matrix4();

function readRow(resident:Resident){
  const {root,surface,wire:line}=resident,{material:fill,geometry:faces}=surface,{material:wire,geometry:edges}=line;
  if(!root.visible||root.children.length!==2||root.children[0]!==surface||root.children[1]!==line||root.renderOrder!==0||
    !staticChild(surface)||!staticChild(line)||!(fill instanceof T.MeshStandardMaterial)||!(wire instanceof T.LineBasicMaterial)||
    !materialOpaque(fill)||!materialOpaque(wire)||!surface.castShadow||!surface.receiveShadow||line.castShadow||line.receiveShadow||
    !geometryWhole(faces)||!geometryWhole(edges)||faces.groups.length||edges.groups.length||!faces.index||edges.index||
    !(root.matrix.determinant()>0))return;
  const p=attribute(faces,"position"),n=attribute(faces,"normal"),e=attribute(edges,"position");
  if(!p||!n||p.count!==n.count||!e||e.count%2||!p.count||!faces.index.count)return;
  const origin=new T.Vector3().setFromMatrixPosition(root.matrix).divideScalar(TILE).floor().multiplyScalar(TILE);
  if(!origin.toArray().every(Number.isFinite))return;
  const bytes=p.count*24+e.count*12+faces.index.count*4;
  return {fill,wire,origin,bytes,row:{resident,matrix:root.matrix.clone(),faces,edges}};
}

function proxies({rows,origin,fill,wire}:Tile):Prepared["objects"]{
  const count=(select:(r:Row)=>number)=>rows.reduce((sum,r)=>sum+select(r),0);
  const xyz=new Float32Array(count(r=>r.faces.getAttribute("position").count)*3);
  const normals=new Float32Array(xyz.length);
  const edges=new Float32Array(count(r=>r.edges.getAttribute("position").count)*3);
  const indices=xyz.length/3<=65536?new Uint16Array(count(r=>r.faces.index!.count)):new Uint32Array(count(r=>r.faces.index!.count));
  const matrix=new T.Matrix4(),m3=new T.Matrix3(),p=new T.Vector3();
  let fi=0,ei=0,ii=0;
  function copy(src:T.BufferAttribute,dst:Float32Array,at:number,normal=false){
    for(let i=0;i<src.count;i++){
      p.fromBufferAttribute(src,i);
      if(normal)p.applyMatrix3(m3);else p.applyMatrix4(matrix);
      const x=Math.fround(p.x),y=Math.fround(p.y),z=Math.fround(p.z);
      if(!Number.isFinite(x)||!Number.isFinite(y)||!Number.isFinite(z)||
        Math.max(Math.abs(x-p.x),Math.abs(y-p.y),Math.abs(z-p.z))>MAX_DRIFT)return false;
      dst[at++]=x;dst[at++]=y;dst[at++]=z;
    }
    return true;
  }
  for(const row of rows){
    matrix.copy(row.matrix);matrix.elements[12]-=origin.x;matrix.elements[13]-=origin.y;matrix.elements[14]-=origin.z;
    m3.getNormalMatrix(matrix);
    const i=row.faces.index!,p=attribute(row.faces,"position")!,e=attribute(row.edges,"position")!;
    if(!copy(p,xyz,fi)||!copy(attribute(row.faces,"normal")!,normals,fi,true)||!copy(e,edges,ei))return;
    for(let k=0;k<i.count;k++)indices[ii++]=i.getX(k)+fi/3;
    fi+=p.count*3;ei+=e.count*3;
  }
  const geometry=new T.BufferGeometry().setIndex(new T.BufferAttribute(indices,1))
    .setAttribute("position",new T.BufferAttribute(xyz,3)).setAttribute("normal",new T.BufferAttribute(normals,3));
  const strokes=new T.BufferGeometry().setAttribute("position",new T.BufferAttribute(edges,3));
  geometry.computeBoundingSphere();strokes.computeBoundingSphere();
  const mesh=new T.Mesh(geometry,fill),line=new T.LineSegments(strokes,wire);
  mesh.castShadow=true;mesh.receiveShadow=true;
  mesh.name="exact-cad-body-display-batch";
  mesh.userData.exactBodyBatchSources=Object.freeze(rows.map(r=>r.resident.surface.uuid));
  line.name="exact-cad-body-edge-display-batch";
  for(const object of [mesh,line]){object.position.copy(origin);object.raycast=()=>{};}
  return [mesh,line];
}
/** Bounds of the real original fill and wire, in the display root frame.
 * Box corners transform conservatively even for nonuniform placement. */
function tileBound(tile:Tile):T.Box3|undefined {
  const result=new T.Box3(),box=new T.Box3();
  for(const row of tile.rows)for(const geometry of [row.faces,row.edges]){
    if(!geometry.boundingBox)geometry.computeBoundingBox();
    if(!geometry.boundingBox||geometry.boundingBox.isEmpty())return;
    result.union(box.copy(geometry.boundingBox).applyMatrix4(row.matrix));
  }
  return finiteBox(result)?result:undefined;
}
function finiteBox({min,max}:T.Box3){return min.x<=max.x&&min.y<=max.y&&min.z<=max.z&&
  Number.isFinite(min.x)&&Number.isFinite(min.y)&&Number.isFinite(min.z)&&Number.isFinite(max.x)&&Number.isFinite(max.y)&&Number.isFinite(max.z);}
function demandFrustum(camera:T.Camera|undefined,group:T.Group):T.Frustum|undefined{
  if(!(camera instanceof T.OrthographicCamera||camera instanceof T.PerspectiveCamera))return;
  camera.updateWorldMatrix(true,false);group.updateWorldMatrix(true,false);
  const m=new T.Matrix4().multiplyMatrices(camera.projectionMatrix,camera.matrixWorldInverse);
  if(!m.elements.every(Number.isFinite)||!group.matrixWorld.elements.every(Number.isFinite))return;
  const frustum=new T.Frustum().setFromProjectionMatrix(m,camera.coordinateSystem);
  return frustum.planes.every(p=>Number.isFinite(p.constant)&&p.normal.toArray().every(Number.isFinite))?frustum:undefined;
}
function outsideView(bound:T.Box3|undefined,frustum:T.Frustum,world:T.Matrix4,scratch:T.Box3){
  if(!bound||!finiteBox(scratch.copy(bound).applyMatrix4(world)))return false;
  // Account for tile float32 conversion, as well as world scale. Unknown or
  // intersecting bounds are materialized before drawing, never blanked.
  const {min,max}=scratch;const extent=Math.max(1,Math.abs(min.x),Math.abs(min.y),Math.abs(min.z),Math.abs(max.x),Math.abs(max.y),Math.abs(max.z));
  scratch.expandByScalar(Math.max(MAX_DRIFT*2,extent*2**-21));
  return !frustum.intersectsBox(scratch);
}

function sameRows(a:Tile,b:Tile){
  return a.rows.length===b.rows.length&&a.rows.every((r,i)=>{
    const s=b.rows[i];return r.resident===s.resident&&r.faces===s.faces&&r.edges===s.edges&&r.matrix.equals(s.matrix);
  });
}

/** Draw-only opaque root presentation. Preserve exact original renderer
 * objects and face/edge ordinals for click, marquee, overlays, export and
 * every non-viewport consumer. Cache and cull bounded tile/material pairs.
 * Reconcile affected tiles on native read changes, not on camera movement. */
export class ExactCadBodyBatch {
  #dirty=true;
  #deferred:Prepared[]=[];
  #demandPose?:{projection:T.Matrix4;inverse:T.Matrix4;world:T.Matrix4;coordinateSystem:number};
  #prepared=new Map<string,Prepared>();
  #replaced=new Set<T.Object3D>();
  #drawObjects:T.Object3D[]=[];
  #tilePairs:NativeLodPairV2[]=[];
  #lodPairs:NativeLodPairV2[]=[];
  get tilePairs():readonly NativeLodPairV2[]{return this.#tilePairs;}
  get lodPairs():readonly NativeLodPairV2[]{return this.#lodPairs;}
  #drawChildren=new WeakMap<T.Object3D[],T.Object3D[]>();
  constructor(private readonly group:T.Group){
    group.addEventListener("childadded",()=>this.invalidate());
    group.addEventListener("childremoved",()=>this.invalidate());
  }
  invalidate(){this.#dirty=true;}
  #dispose(items:Prepared){
    for(const object of items.objects??[]){object.parent=null;object.geometry.dispose();}
  }
  dispose(){
    for(const item of this.#prepared.values())this.#dispose(item);
    this.#prepared.clear();this.#deferred=[];this.#demandPose=undefined;this.#replaced.clear();this.#drawObjects=[];this.#tilePairs=[];this.#lodPairs=[];
    this.#drawChildren=new WeakMap();this.#dirty=true;
  }
  #prepare(residents:ReadonlyMap<string,Resident>,frustum?:T.Frustum){
    if(residents.size<MIN_BODIES){
      this.dispose();this.#collectLodPairs(residents);this.#dirty=false;return;
    }
    const buckets=new Map<string,Tile>(),segments=new Map<string,number>();
    for(const resident of residents.values()){
      if(resident.root.parent!==this.group)continue;
      const admitted=readRow(resident);if(!admitted)continue;
      const {origin,fill,wire,row,bytes}=admitted;
      if(bytes>MAX_TILE_BYTES)continue;
      const prefix=[fill.id,wire.id,...origin.toArray()].join(":");
      let segment=segments.get(prefix)??0,key=prefix+":"+segment,tile=buckets.get(key);
      if(tile&&tile.bytes+bytes>MAX_TILE_BYTES){
        segments.set(prefix,++segment);key=prefix+":"+segment;tile=undefined;
      }
      if(!tile)buckets.set(key,tile={origin,fill,wire,rows:[],bytes:0});
      tile.rows.push(row);tile.bytes+=bytes;
    }
    const next=new Map<string,Prepared>(),deferred:Prepared[]=[];
    const scratch=new T.Box3();let used=0;
    for(const [id,tile] of buckets){
      if(tile.rows.length<2||used+tile.bytes>BUDGET)continue;
      const before=this.#prepared.get(id);
      const item=before&&sameRows(before.tile,tile)?before:{tile,objects:undefined,attempted:false,bound:frustum?tileBound(tile):undefined,
        maxMemberRadius:tile.rows.reduce((r,row)=>Math.max(r,nativeLodMemberRadiusV2(row.faces,row.edges)*row.matrix.getMaxScaleOnAxis()),0)};
      if(!item.attempted){
        if(frustum&&outsideView(item.bound,frustum,this.group.matrixWorld,scratch))deferred.push(item);
        else {item.objects=proxies(tile);item.attempted=true;}
      }
      next.set(id,item);
      // Preserve the existing allocation ceiling, including reserved deferred tiles.
      // A bad visible proxy keeps its exact original resident instead.
      if(!item.attempted||item.objects)used+=tile.bytes;
    }
    for(const [id,item] of this.#prepared)if(next.get(id)!==item)this.#dispose(item);
    this.#prepared=next;this.#deferred=deferred;
    this.#collectDrawObjects(residents);this.#dirty=false;
  }
  #changedDemandPose(camera:T.Camera){
    const pose=this.#demandPose;
    if(pose&&pose.coordinateSystem===camera.coordinateSystem&&pose.projection.equals(camera.projectionMatrix)&&
      pose.inverse.equals(camera.matrixWorldInverse)&&pose.world.equals(this.group.matrixWorld))return false;
    this.#demandPose={projection:camera.projectionMatrix.clone(),inverse:camera.matrixWorldInverse.clone(),
      world:this.group.matrixWorld.clone(),coordinateSystem:camera.coordinateSystem};
    return true;
  }
  #reveal(residents:ReadonlyMap<string,Resident>,frustum:T.Frustum){
    if(!this.#deferred.length)return;
    const scratch=new T.Box3(),remaining:Prepared[]=[];
    for(const item of this.#deferred){
      if(outsideView(item.bound,frustum,this.group.matrixWorld,scratch)){remaining.push(item);continue;}
      item.objects=proxies(item.tile);item.attempted=true;
    }
    if(remaining.length===this.#deferred.length)return;
    this.#deferred=remaining;this.#collectDrawObjects(residents);
  }
  #collectDrawObjects(residents:ReadonlyMap<string,Resident>){
    const replaced=new Set<T.Object3D>(),drawObjects:T.Object3D[]=[];
    for(const item of this.#prepared.values()){
      if(item.attempted&&!item.objects)continue;
      for(const {resident} of item.tile.rows)replaced.add(resident.root);
      for(const obj of item.objects??[]){obj.parent=this.group;drawObjects.push(obj);}
    }
    this.#replaced=replaced;this.#drawObjects=drawObjects;
    this.#tilePairs=Array.from(this.#prepared.values()).flatMap(item=>item.objects?[{surface:item.objects[0],wire:item.objects[1],maxMemberRadius:item.maxMemberRadius}]:[]);
    this.#collectLodPairs(residents);this.#drawChildren=new WeakMap();
  }
  #collectLodPairs(residents:ReadonlyMap<string,Resident>){
    this.#lodPairs=[...this.#tilePairs];
    for(const row of residents.values()){
      // Local subobject overlays add a third child: keep those selected bodies full detail.
      if(!this.#replaced.has(row.root)&&row.root.parent===this.group&&row.root.visible&&
        row.root.children.length===2&&row.root.children[0]===row.surface&&row.root.children[1]===row.wire)
        this.#lodPairs.push({surface:row.surface,wire:row.wire});
    }
  }
  render<TOutput>(residents:ReadonlyMap<string,Resident>,draw:()=>TOutput,demandCamera?:T.Camera):TOutput{
    const frustum=(this.#dirty||this.#deferred.length)?demandFrustum(demandCamera,this.group):undefined;
    // A shadow pass or invalid view must restore every caster. Reuse cached
    // proxies, then the ordinary admission/budget path builds the rest once.
    if(this.#dirty||(!frustum&&this.#deferred.length)){
      this.#demandPose=undefined;this.#prepare(residents,frustum);
      if(frustum&&demandCamera)this.#changedDemandPose(demandCamera);
    }else if(frustum&&demandCamera&&this.#changedDemandPose(demandCamera))this.#reveal(residents,frustum);
    if(!this.#replaced.size)return draw();
    const originals=this.group.children;
    let children=this.#drawChildren.get(originals);
    if(!children){
      children=[...originals.filter(child=>!this.#replaced.has(child)),...this.#drawObjects];
      this.#drawChildren.set(originals,children);
    }
    this.group.children=children;
    try{return draw();}
    finally{this.group.children=originals;}
  }
}
