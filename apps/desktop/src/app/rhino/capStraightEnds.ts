import { canMeasureVolume } from "../../core/meshVolumeGate";
import { crossPt, dotPt, subPt, type Pt } from "../../core/geometry/math";
import { computeMeshStats } from "../../core/geometry/meshReadMetrics";
import { EPS, PLANE_EPS, projectPlanarRing, simple, triangulate } from "../../core/geometry/planarRing";
import type { TriMeshData } from "../../types/blueprint";

/** Certify one straight normal sweep of a simple polygon, not two unrelated
 * holes. Ring and side indices use the caller's exact-position topology;
 * distinct render vertices, normals and tessellation of the walls stay intact. */
export function capStraightEnds(
  mesh: TriMeshData, points: Pt[], indices: number[], first: number[], second: number[],
): TriMeshData {
  const unsupported = () => Error("Two openings require matching axis-plane ends of one straight shell.");
  const n=first.length;
  if (n<3 || n!==second.length || points.length!==2*n || indices.length!==6*n) throw unsupported();

  const axis=[0,1,2].find(k=>points[first[0]][k]!==points[second[0]][k] &&
    first.every(i=>points[i][k]===points[first[0]][k]) &&
    second.every(i=>points[i][k]===points[second[0]][k]));
  if (axis===undefined) throw unsupported();
  // A geometric tolerance here could confuse neighboring authored knots.
  // Exact equality of both in-plane coordinates proves correspondence even
  // for arbitrarily close distinct knots; this release does not certify shear.
  const sameSample=(p:Pt,q:Pt)=>p[(axis+1)%3]===q[(axis+1)%3] && p[(axis+2)%3]===q[(axis+2)%3];
  const offset=second.findIndex(i=>sameSample(points[first[0]],points[i]));
  if (offset<0) throw unsupported();
  const opposite=first.map((_,i)=>second[(offset+n-i)%n]);
  const height=points[opposite[0]][axis]-points[first[0]][axis];
  if (first.some((id,i)=>!sameSample(points[id],points[opposite[i]]))) throw unsupported();
  const a=projectPlanarRing(points,first), b=projectPlanarRing(points,second);
  if (!a.ok || !b.ok || !(height*a.z[axis]<0) || !(height*b.z[axis]>0)) throw unsupported();

  // Every boundary segment must actually be bridged by exactly one of the two
  // possible complete wall quads. A matching pair of end shapes alone isn't proof.
  const triangle=(a:number,b:number,c:number)=>[a,b,c].sort((x,y)=>x-y).join(":");
  const walls=new Set<string>();
  for(let i=0;i<indices.length;i+=3) walls.add(triangle(indices[i],indices[i+1],indices[i+2]));
  if (walls.size!==2*n) throw unsupported();
  for(let i=0;i<n;i++){
    const j=(i+1)%n;
    const p=first[i],q=first[j],r=opposite[j],s=opposite[i];
    const throughR=[triangle(p,q,r),triangle(p,r,s)];
    const throughS=[triangle(p,q,s),triangle(q,r,s)];
    const pair=[throughR,throughS].find(candidate=>candidate.every(key=>walls.has(key)));
    if (!pair) throw unsupported();
    pair.forEach(key=>walls.delete(key));
  }
  if (walls.size || !simple(a.points) || !simple(b.points)) throw unsupported();

  const out={...mesh,positions:mesh.positions.slice(),normals:mesh.normals.slice(),indices:mesh.indices.slice()};
  let twiceArea=0;
  for (const [domain,ring] of [[a,first],[b,second]] as const){
    const base=out.positions.length;
    const faces=triangulate(domain.points,ring.map((_,i)=>base+i));
    if (!faces) throw unsupported();
    for(const id of ring){ out.positions.push([...points[id]]); out.normals.push([...domain.z]); }
    for(const face of faces) out.indices.push(...face);
    if (ring===first) {
      twiceArea=ring.reduce((sum,id,i)=>sum+dotPt(domain.z,crossPt(
        subPt(points[id],domain.origin),subPt(points[ring[(i+1)%n]],domain.origin)
      )),0);
    }
  }
  const expected=Math.abs(height)*twiceArea/2;
  const {volume}=computeMeshStats(out);
  if (!(expected>0 && Number.isFinite(expected) && Math.abs(volume-expected)<=expected*Math.max(64*EPS,8*PLANE_EPS)
      && canMeasureVolume(out,volume))) throw Error("Did not produce one outward closed shell.");
  return out;
}
