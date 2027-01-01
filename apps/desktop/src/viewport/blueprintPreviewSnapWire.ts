import type {TriMeshData} from "../types/blueprint";
import type {SnapCandidate} from "./osnap";
import type {PreparedSnapPointIndex} from "./snapPointIndex";
type Mesh=Pick<TriMeshData,"id"|"positions"|"edges"|"indices">;
type Pt=[number,number,number];
export type PackedPreviewSnapMeshes={rows:Uint32Array;positions:Float64Array;edges:Float64Array;indices:Float64Array};
export type PackedPreviewSnapReply={xyz:Float64Array;kinds:Uint8Array;index?:PreparedSnapPointIndex};
const kinds=["End","Point","Mid","Cen","Quad","Node","Vertex"] as const;
/** Pack only what the existing snap algorithm actually reads. Float64 retains
 * every authored world coordinate; no rounding, sampling, or normals cloned. */
export function packPreviewSnapMeshes(meshes:readonly Mesh[],hidden:ReadonlySet<string>):PackedPreviewSnapMeshes {
  const visible=meshes.filter(m=>!hidden.has(m.id));
  let pn=0,en=0,in_=0;
  for(const m of visible){pn+=m.positions.length;en+=m.edges?.length??0;in_+=m.indices?.length??0;}
  const rows=new Uint32Array(visible.length*3),positions=new Float64Array(pn*3),edges=new Float64Array(en*3),indices=new Float64Array(in_);
  let pi=0,ei=0,ii=0;
  visible.forEach((m,k)=>{
    rows[k*3]=m.positions.length;rows[k*3+1]=m.edges?.length??0;rows[k*3+2]=m.indices?.length??0;
    for(const p of m.positions){positions.set(p,pi);pi+=3;}
    for(const p of m.edges??[]){edges.set(p,ei);ei+=3;}
    for(const i of m.indices??[])indices[ii++]=i;
  });
  return {rows,positions,edges,indices};
}
export function unpackPreviewSnapMeshes(w:PackedPreviewSnapMeshes):Mesh[] {
  let pi=0,ei=0,ii=0;
  const pts=(data:Float64Array,start:number,count:number):Pt[]=>{
    const out:Pt[]=[];for(let i=start;i<start+count*3;i+=3)out.push([data[i],data[i+1],data[i+2]]);return out;
  };
  const result:Mesh[]=[];
  for(let k=0;k<w.rows.length;k+=3){
    const p=w.rows[k],e=w.rows[k+1],i=w.rows[k+2];
    result.push({id:String(k/3),positions:pts(w.positions,pi,p),edges:pts(w.edges,ei,e),indices:Array.from(w.indices.subarray(ii,ii+i))});
    pi+=p*3;ei+=e*3;ii+=i;
  }
  return result;
}
export function packPreviewSnapReply(points:readonly SnapCandidate[],index?:PreparedSnapPointIndex):PackedPreviewSnapReply {
  const xyz=new Float64Array(points.length*3),codes=new Uint8Array(points.length);
  points.forEach((p,i)=>{xyz.set(p.point,i*3);codes[i]=kinds.indexOf(p.kind as typeof kinds[number]);});
  return {xyz,kinds:codes,index};
}
export function unpackPreviewSnapReply(r:PackedPreviewSnapReply):SnapCandidate[]|undefined {
  if(!(r?.xyz instanceof Float64Array)||!(r.kinds instanceof Uint8Array)||r.xyz.length!==r.kinds.length*3)return;
  const rows:SnapCandidate[]=[];
  for(let i=0;i<r.kinds.length;i++){
    const kind=kinds[r.kinds[i]];if(!kind)return;
    rows.push({point:[r.xyz[i*3],r.xyz[i*3+1],r.xyz[i*3+2]],kind});
  }
  return rows;
}
