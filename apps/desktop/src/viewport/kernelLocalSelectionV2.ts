import * as T from "three";
import type {KernelDisplayPickV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";

const vec=(p:readonly number[])=>new T.Vector3(p[0],p[1],p[2]);
type Tuple=KernelRenderCacheV2["positions"][number];
const geometry=(coords:number[])=>new T.BufferGeometry().setAttribute("position",new T.Float32BufferAttribute(coords,3));

/** Pure presentation derived from a body-qualified authored ID. The overlay is
 * parented to the resident so all coordinates remain placement-local. */
export function localSelectionOverlay(cache:KernelRenderCacheV2,pick:KernelDisplayPickV2,
    fill:T.Material,stroke:T.Material,vertex?:T.PointsMaterial):T.Group|undefined {
  const root=new T.Group();
  const line=(coords:number[],name:string)=>{
    if(!coords.length)return;
    const item=new T.LineSegments(geometry(coords),stroke);
    item.name=name;item.renderOrder=3;root.add(item);
  };
  if(pick.kind==="vertex"){
    const row=cache.topologyVertices?.find(v=>v.id===pick.id);
    if(!vertex||!row)return;
    const visible=cache.bodyClass==="subd"?cache.subdLimitVertices?.find(v=>v.id===row.id):undefined;
    const marker=new T.Points(geometry([...(visible??row).position]),vertex);
    marker.name="exact-selected-vertex";marker.renderOrder=3;root.add(marker);
  } else if(pick.kind==="edge"){
    const chords:number[]=[];
    cache.edgeSegmentIds.forEach((id,i)=>{if(id===pick.id)chords.push(...cache.edges[2*i],...cache.edges[2*i+1]);});
    line(chords,"exact-selected-edge");
  } else {
    const coords:number[]=[],bounds=new T.Box3(),center=new T.Vector3();
    const boundary=new Map<string,{a:Tuple;b:Tuple;count:number}>();
    let weight=0;
    function incidence(a:Tuple,b:Tuple){
      const ka=a.join(","),kb=b.join(","),key=ka<kb?ka+"|"+kb:kb+"|"+ka;
      const entry=boundary.get(key);
      if(entry)entry.count++;else boundary.set(key,{a,b,count:1});
    }
    cache.triangleFaceIds.forEach((id,i)=>{
      if(id!==pick.id)return;
      const a=cache.positions[cache.indices[3*i]],b=cache.positions[cache.indices[3*i+1]],c=cache.positions[cache.indices[3*i+2]];
      const A=vec(a),B=vec(b),C=vec(c),area=new T.Vector3().crossVectors(B.clone().sub(A),C.clone().sub(A)),w=area.length();
      if(!w)return;
      coords.push(...a,...b,...c);incidence(a,b);incidence(b,c);incidence(c,a);
      bounds.expandByPoint(A).expandByPoint(B).expandByPoint(C);
      center.addScaledVector(A.add(B).add(C),w/3);weight+=w;
    });
    if(coords.length){
      const mesh=new T.Mesh(geometry(coords),fill);mesh.name="exact-selected-face";mesh.renderOrder=2;root.add(mesh);
      const rim:number[]=[];
      for(const {a,b,count} of boundary.values())if(count===1)rim.push(...a,...b);
      line(rim,"exact-selected-boundary");
      // Project the area centroid back onto the face: on a concave/curved
      // patch its centroid can be in air, or the averaged normals can cancel.
      center.divideScalar(weight);
      const triangle=new T.Triangle(),point=new T.Vector3(),anchor=new T.Vector3(),normal=new T.Vector3();
      let nearest=Infinity;
      for(let k=0;k<coords.length;k+=9){
        triangle.a.fromArray(coords,k);triangle.b.fromArray(coords,k+3);triangle.c.fromArray(coords,k+6);
        triangle.closestPointToPoint(center,point);
        const dist=point.distanceToSquared(center);
        if(dist<nearest){nearest=dist;anchor.copy(point);triangle.getNormal(normal);}
      }
      if(Number.isFinite(nearest)){
        center.copy(anchor);
        const span=bounds.getSize(new T.Vector3()).length()*.2,tip=center.clone().addScaledVector(normal,span);
        const head=tip.clone().addScaledVector(normal,-span*.22);
        const side=new T.Vector3().crossVectors(normal,Math.abs(normal.z)<.85?new T.Vector3(0,0,1):new T.Vector3(1,0,0)).setLength(span*.1);
        line([...center.toArray(),...tip.toArray(),...head.clone().add(side).toArray(),...tip.toArray(),
          ...head.sub(side).toArray(),...tip.toArray()],"exact-selected-normal");
      }
    }
  }
  return root.children.length?root:undefined;
}

/** Resolve a visible native corner within the same component-pick aperture.
 * Tessellation points never enter this table. Check occlusion at the corner
 * itself: an edge of the rear shell may project into a front-face aperture. */
export function frontNativeVertex(cache:KernelRenderCacheV2,surface:T.Object3D,hit:T.Vector3,
    ray:T.Raycaster,camera:T.Camera,radius:number,blockers:(probe:T.Raycaster)=>T.Object3D[],touching?:(object:T.Object3D)=>boolean){
  if(!(radius>0)||!cache.topologyVertices?.length||
      !(camera instanceof T.PerspectiveCamera||camera instanceof T.OrthographicCamera))return;
  const probe=new T.Raycaster(undefined,undefined,ray.near,ray.far);probe.layers.mask=ray.layers.mask;
  let best:{index:number;point:T.Vector3;offset:number;depth:number;id:string}|undefined;
  for(const [index,row] of cache.topologyVertices.entries()){
    const visible=cache.bodyClass==="subd"?cache.subdLimitVertices?.[index]:undefined;
    const point=vec(visible?.id===row.id?visible.position:row.position).applyMatrix4(surface.matrixWorld),offset=ray.ray.distanceSqToPoint(point);
    if(offset>radius*radius||hit.distanceToSquared(point)>(1.75*radius)**2)continue;
    const uv=point.clone().project(camera);
    if(uv.z< -1||uv.z>1)continue;
    probe.setFromCamera(new T.Vector2(uv.x,uv.y),camera);
    const depth=probe.ray.origin.distanceTo(point),eps=Math.max(1e-7,depth*1e-7);
    if(probe.intersectObjects(blockers(probe),false).some(h=>h.point.clone().project(camera).z>=-1&&
        (h.distance<depth-eps||(h.object!==surface&&h.distance<=depth+eps&&!touching?.(h.object)))))continue;
    if(!best||offset<best.offset||(offset===best.offset&&(depth<best.depth||(depth===best.depth&&row.id<best.id))))
      best={index,point,offset,depth,id:row.id};
  }
  return best;
}

/** Distinct topological edges may validly meet at one vertex; only reject
 * a positive length of common collinear geometry at the selected hit. */
function overlapping(a:T.Vector3,b:T.Vector3,c:T.Vector3,d:T.Vector3,hit:T.Vector3,eps:number){
  const axis=b.clone().sub(a),length=axis.length();if(length<=eps)return false;axis.divideScalar(length);
  const C=c.clone().sub(a),D=d.clone().sub(a);
  if(C.clone().cross(axis).length()>eps||D.clone().cross(axis).length()>eps)return false;
  const u=C.dot(axis),v=D.dot(axis),lo=Math.max(0,Math.min(u,v)),hi=Math.min(length,Math.max(u,v));
  const t=hit.clone().sub(a).dot(axis);
  return hi-lo>eps&&t>=lo-eps&&t<=hi+eps;
}
/** Reject occluded candidates at their own projected locations, not merely at
 * the cursor. A corner tie is resolved by stable topology ID, not array order. */
export function frontEdgeIndex(cache:KernelRenderCacheV2,wire:T.LineSegments,hits:T.Intersection[],
    ray:T.Raycaster,camera:T.Camera,blockers:(probe:T.Raycaster)=>T.Object3D[],surface:T.Object3D,touching?:(object:T.Object3D)=>boolean,screenOffset?:(point:T.Vector3)=>number){
  if(!(camera instanceof T.OrthographicCamera||camera instanceof T.PerspectiveCamera))return;
  const probe=new T.Raycaster(undefined,undefined,ray.near,ray.far);probe.layers.mask=ray.layers.mask;
  const candidates=hits.flatMap(hit=>{
    const index=Math.floor(hit.index!/2),id=cache.edgeSegmentIds[index];
    if(!id)return [];
    const uv=hit.point.clone().project(camera);probe.setFromCamera(new T.Vector2(uv.x,uv.y),camera);
    const depth=probe.ray.origin.distanceTo(hit.point),eps=Math.max(1e-7,depth*1e-7);
    const covers=probe.intersectObjects(blockers(probe),false).filter(h=>h.point.clone().project(camera).z>=-1);
    if(covers.some(h=>h.distance<depth-eps||(h.object!==surface&&h.distance<=depth+eps&&!touching?.(h.object))))return [];
    return [{index,id,point:hit.point,offset:screenOffset?.(hit.point)??ray.ray.distanceToPoint(hit.point),depth}];
  });
  candidates.sort((a,b)=>Math.abs(a.offset-b.offset)>1e-8?a.offset-b.offset:Math.abs(a.depth-b.depth)>1e-7?a.depth-b.depth:a.id<b.id?-1:a.id>b.id?1:a.index-b.index);
  const best=candidates[0];if(!best)return;
  const end=(idx:number)=>vec(cache.edges[idx]).applyMatrix4(wire.matrixWorld);
  for(const other of candidates.slice(1)){
    if(other.id!==best.id&&overlapping(end(2*best.index),end(2*best.index+1),
      end(2*other.index),end(2*other.index+1),best.point,1e-7))return null;
  }
  return best.index;
}
