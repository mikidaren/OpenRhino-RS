import {Vector3} from "three";
import type {KernelDisplayPickV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";

type XYZ = readonly [number,number,number];
export interface ExactSubGripFrameV2 { center:[number,number,number]; normal:[number,number,number]; tangent?:[number,number,number] }
const vector=(p:XYZ)=>new Vector3(...p);
const at=(p:{x:number;y:number;z:number})=>new Vector3(p.x,p.y,p.z);

/** Compute a display-only grip, never an edit target. Curved faces and curved
 * edges cannot use the current planar/straight Rust direct-edit commands. */
export function exactSubGripFrameV2(cache:KernelRenderCacheV2,pick:KernelDisplayPickV2):ExactSubGripFrameV2|undefined {
  if(cache.bodyId!==pick.bodyId)return;
  const {placement:p}=cache, x=at(p.x_axis),y=at(p.y_axis),z=at(p.normal);
  const direction=(v:Vector3)=>x.clone().multiplyScalar(v.x).addScaledVector(y,v.y).addScaledVector(z,v.z);
  if(pick.kind==="vertex"){
    const row=cache.topologyVertices?.find(v=>v.id===pick.id);
    if(!row)return;
    return {center:direction(vector(row.position)).add(at(p.origin)).toArray(),normal:[0,0,1]};
  }
  const center=new Vector3(), normal=new Vector3(); let weight=0;let edgeDirection:Vector3|undefined;
  if(pick.kind==="face"){
    const boundary=new Map<string,{a:Vector3;b:Vector3;count:number}>();
    const record=(u:Vector3,v:Vector3)=>{
      const ku=`${u.x},${u.y},${u.z}`,kv=`${v.x},${v.y},${v.z}`;
      const key=ku<kv?`${ku}|${kv}`:`${kv}|${ku}`;
      const entry=boundary.get(key);
      if(entry)entry.count++;else boundary.set(key,{a:u.clone(),b:v.clone(),count:1});
    };
    for(let i=0;i<cache.triangleFaceIds.length;i++){
      if(cache.triangleFaceIds[i]!==pick.id)continue;
      const ids=cache.indices.slice(i*3,i*3+3);
      const [a,b,c]=ids.map(j=>vector(cache.positions[j]));
      const n=b.clone().sub(a).cross(c.clone().sub(a)),area=n.length();
      if(!(area>0))continue;
      n.divideScalar(area);
      // Use outward normals published by Rust, rather than assuming a particular winding.
      if(n.dot(vector(cache.normals[ids[0]]))<0)n.negate();
      if(weight&&n.dot(normal)<1-1e-9)return;
      if(!weight)normal.copy(n);
      record(a,b);record(b,c);record(c,a);
      center.addScaledVector(a.add(b).add(c),area/3);weight+=area;
    }
    if(weight){
      let bestHoriz:Vector3|undefined,bestHorizLen=-1,bestAny:Vector3|undefined,bestAnyLen=-1;
      for(const {a,b,count} of boundary.values()){
        if(count!==1)continue;
        const proj=b.clone().sub(a);
        proj.addScaledVector(normal,-proj.dot(normal));
        const len=proj.length();
        if(len<=1e-9)continue;
        const worldDir=direction(proj.divideScalar(len)).normalize();
        if(Math.abs(worldDir.z)<1e-4&&len>bestHorizLen){bestHoriz=worldDir;bestHorizLen=len;}
        if(len>bestAnyLen){bestAny=worldDir;bestAnyLen=len;}
      }
      edgeDirection=bestHoriz??bestAny;
    }
  }else{
    // MoveEdge is certified only on a straight segment. Do not assume a
    // tessellated chord is a durable editable curve.
    let a:Vector3|undefined,b:Vector3|undefined;
    for(let i=0;i<cache.edgeSegmentIds.length;i++)if(cache.edgeSegmentIds[i]===pick.id){
      if(a)return;
      a=vector(cache.edges[2*i]);b=vector(cache.edges[2*i+1]);
    }
    if(!a||!b||a.equals(b))return;
    center.copy(a).add(b).multiplyScalar(.5);weight=1;
    const tangent=b.clone().sub(a).normalize();edgeDirection=direction(tangent).normalize();
    // Seam vertices on different faces need not have the same buffer index.
    // Select a reproducible incident support, never an unrelated face normal.
    let support:string|undefined;
    for(let i=0;i<cache.triangleFaceIds.length;i++){
      const ids=cache.indices.slice(i*3,i*3+3),points=ids.map(j=>vector(cache.positions[j]));
      if(!points.some(v=>v.equals(a!))||!points.some(v=>v.equals(b!)))continue;
      const id=cache.triangleFaceIds[i]; if(support!==undefined&&id>=support)continue;
      const n=vector(cache.normals[ids[0]]).normalize();
      if(!n.lengthSq()||Math.abs(n.dot(tangent))>1e-6)continue;
      normal.copy(n);support=id;
    }
    if(!support)return;
  }
  if(!weight)return;
  const pos=direction(center.divideScalar(weight)).add(at(p.origin)),n=direction(normal).normalize();
  if(![...pos.toArray(),...n.toArray()].every(Number.isFinite)||n.lengthSq()<.99)return;
  return {center:pos.toArray(),normal:n.toArray(),...(edgeDirection?{tangent:edgeDirection.toArray()}:{})};
}
