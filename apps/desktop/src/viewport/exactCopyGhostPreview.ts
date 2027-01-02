import * as THREE from "three";
import type {TriMeshData} from "../types/blueprint";
type Pt=[number,number,number];
export type ExactCopyGhostPreview={source:TriMeshData;cursor:Pt;picked:readonly Pt[]};
type Shared={geometry:THREE.BufferGeometry;material:THREE.Material};
type State={
  source:TriMeshData;root:THREE.Group;placements:THREE.Group[];picked?:readonly Pt[];
  surface?:Shared;wire?:Shared;points?:Shared;markers?:THREE.Points<THREE.BufferGeometry,THREE.PointsMaterial>;
};
const retained=new WeakMap<THREE.Group,State>();
function attribute(rows:readonly Pt[]){
  const flat=new Float32Array(rows.length*3);
  for(let i=0;i<rows.length;i++)flat.set(rows[i],i*3);
  return new THREE.BufferAttribute(flat,3);
}
function geometry(rows:readonly Pt[]){
  const g=new THREE.BufferGeometry();
  g.setAttribute("position",attribute(rows));g.computeBoundingBox();g.computeBoundingSphere();
  return g;
}
const markerMaterial=()=>new THREE.PointsMaterial({color:0xe0f7ff,size:7,sizeAttenuation:false,
  transparent:true,opacity:.98,depthTest:false});
function create(group:THREE.Group,source:TriMeshData):State{
  const root=new THREE.Group();root.name="exact-copy-ghost";group.add(root);
  const state:State={source,root,placements:[]};
  const n=source.previewPointCount;
  const pointCount=typeof n==="number"&&Number.isSafeInteger(n)&&n>0&&n<=source.positions.length?n:0;
  const count=source.positions.length-pointCount;
  if(count){
    const g=geometry(source.positions.slice(0,count));
    if(source.normals.length===source.positions.length)g.setAttribute("normal",attribute(source.normals.slice(0,count)));
    if(source.indices.length)g.setIndex(source.indices);
    if(!g.hasAttribute("normal"))g.computeVertexNormals();
    state.surface={geometry:g,material:new THREE.MeshStandardMaterial({color:0x38bdf8,roughness:.38,
      metalness:.06,transparent:true,opacity:.28,depthWrite:false,side:THREE.DoubleSide})};
  }
  if(source.edges.length>=2||state.surface){
    const g=source.edges.length>=2?geometry(source.edges):new THREE.EdgesGeometry(state.surface!.geometry,30);
    state.wire={geometry:g,material:new THREE.LineBasicMaterial({color:0x7dd3fc,transparent:true,opacity:.95,depthTest:false})};
  }
  if(pointCount)state.points={geometry:geometry(source.positions.slice(count)),material:markerMaterial()};
  return state;
}
function placement(state:State,i:number){
  const row=new THREE.Group();row.name="exact-copy-placement-"+i;
  const {surface,wire,points}=state;
  if(surface){
    const mesh=new THREE.Mesh(surface.geometry,surface.material);mesh.renderOrder=9;mesh.name="preview_mesh_"+i;row.add(mesh);
  }
  if(wire){
    const edges=new THREE.LineSegments(wire.geometry,wire.material);edges.renderOrder=11;edges.name="preview_mesh_"+i+"__edges";row.add(edges);
  }
  if(points){
    const cloud=new THREE.Points(points.geometry,points.material);cloud.renderOrder=12;cloud.name="exact-copy-points-"+i;row.add(cloud);
  }
  state.root.add(row);return row;
}
function clear(group:THREE.Group,state:State){
  group.remove(state.root);
  for(const part of [state.surface,state.wire,state.points]){part?.geometry.dispose();part?.material.dispose();}
  if(state.markers){state.markers.geometry.dispose();state.markers.material.dispose();}
  retained.delete(group);
}
function translate(row:THREE.Group,target:Pt,base:Pt){row.position.set(target[0]-base[0],target[1]-base[1],target[2]-base[2]);}

/** The leased native source's actual buffers are uploaded once. Translucent
 * placements retain individual draw order and share geometry/material, so every
 * accepted destination remains visible with no O(vertices × stations) clone. */
export function syncExactCopyGhostPreview(group:THREE.Group,preview:ExactCopyGhostPreview|undefined){
  let state=retained.get(group);
  if(state&&(!preview||state.source!==preview.source||!preview.picked.length)){clear(group,state);state=undefined;}
  if(!preview||!preview.picked.length)return;
  if(!state){state=create(group,preview.source);retained.set(group,state);}
  const {picked,cursor}=preview,base=picked[0];
  if(state.picked!==picked){
    while(state.placements.length>picked.length){state.root.remove(state.placements.pop()!);}
    while(state.placements.length<picked.length)state.placements.push(placement(state,state.placements.length));
    for(let i=1;i<picked.length;i++)translate(state.placements[i],picked[i],base);
    const g=geometry(picked);
    if(state.markers){state.markers.geometry.dispose();state.markers.geometry=g;}
    else{state.markers=new THREE.Points(g,markerMaterial());state.markers.name="exact-copy-pick-markers";state.markers.renderOrder=12;state.root.add(state.markers);}
    state.picked=picked;
  }
  translate(state.placements[0],cursor,base);
}
