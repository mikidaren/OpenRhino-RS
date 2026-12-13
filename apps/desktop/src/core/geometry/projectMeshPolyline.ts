import type { TriMeshData } from '../../types/blueprint';

type Point = [number, number, number];
type View = 'Top' | 'Front' | 'Right';
type Span = { lo:number; hi:number; z:(t:number)=>number };
const eps = 1e-9; // model metres; coincident shared-edge depths are one hit
const axes = {Top:[0,1,2], Front:[0,2,1], Right:[1,2,0]} as const;

/** Orthographic line (both directions) against the displayed triangles, not
 * the limit surface. Pass one explicitly selected target; repeat first point
 * for closed paths. Atomic failure on misses, ambiguity or unstable frames. */
export function projectMeshPolyline(
  pts: readonly Point[], mesh: Pick<TriMeshData,'positions'|'indices'>, view: View
): Point[] {
  const {positions,indices} = mesh;
  if(!Object.prototype.hasOwnProperty.call(axes,view) || pts.length<2 || !indices.length || indices.length%3 ||
     (pts.length-1)*indices.length/3>2_000_000) throw Error('Invalid or oversized projection');
  const [u,v,w]=axes[view];
  const valid=(p:Point)=>p?.length===3 && p.every(Number.isFinite);
  if(!pts.every(valid)||!positions.every(valid)||
     indices.some(i=>!Number.isInteger(i)||i<0||i>=positions.length)) throw Error('Invalid projection input');
  const out:Point[]=[];
  for(let i=1;i<pts.length;i++){
    const a=pts[i-1]!, b=pts[i]!;
    const du=b[u]-a[u], dv=b[v]-a[v], len=Math.hypot(du,dv);
    if(!(len>eps && Number.isFinite(len))) throw Error('Collapsed segment in projection view');
    const spans:Span[]=[];
    for(let j=0;j<indices.length;j+=3){
      const p=positions[indices[j]!]!, q=positions[indices[j+1]!]!, r=positions[indices[j+2]!]!;
      if([u,v].some(k=>Math.max(a[k],b[k])+eps<Math.min(p[k],q[k],r[k]) ||
         Math.min(a[k],b[k])-eps>Math.max(p[k],q[k],r[k]))) continue;
      const det=(x:number,y:number,X:number,Y:number)=>x*Y-y*X;
      const x=q[u]-p[u],y=q[v]-p[v], X=r[u]-p[u],Y=r[v]-p[v];
      const den=det(x,y,X,Y);
      if(Math.abs(den)<=eps*Math.max(eps,Math.hypot(x,y),Math.hypot(X,Y)))
        throw Error('Potential edge-on triangle in projection bounds');
      const weights=(s:Point)=>{
        const l=det(s[u]-p[u],s[v]-p[v],X,Y)/den;
        const m=det(x,y,s[u]-p[u],s[v]-p[v])/den;
        return [1-l-m,l,m];
      };
      // Barycentric coordinates are affine along the source segment.
      const f=weights(a),g=weights(b);
      let lo=0,hi=1;
      for(let k=0;k<3;k++){
        const h=f[k]!,t=g[k]!;
        if(h< -1e-12 && t< -1e-12){lo=2;break}
        if(h< -1e-12)lo=Math.max(lo,h/(h-t));
        else if(t< -1e-12)hi=Math.min(hi,h/(h-t));
      }
      if(lo>hi+1e-13)continue;
      const height=(h:number[])=>p[w]+h[1]!*(q[w]-p[w])+h[2]!*(r[w]-p[w]);
      const z0=height(f),z1=height(g);
      spans.push({lo,hi:Math.max(lo,hi),z:t=>z0+(z1-z0)*t});
    }
    // Compare all depths at every span endpoint. Affine interpolation then
    // guarantees agreement over common intervals, including a shared edge.
    spans.sort((a,b)=>a.lo-b.lo);
    const knots=[...new Set([0,1,...spans.flatMap(s=>[s.lo,s.hi])])].sort((x,y)=>x-y);
    let active:Span[]=[],next=0,covered=0;
    for(const t of knots){
      if((t-covered)*len>eps)throw Error('Projection misses the target');
      active=active.filter(s=>s.hi>=t);
      while(next<spans.length && spans[next]!.lo<=t)active.push(spans[next++]!);
      if(!active.length)throw Error('Projection misses the target');
      if(active.length>128)throw Error('Excessive projection overlap');
      const z=active[0]!.z(t);
      for(const s of active){
        if(!(Math.abs(s.z(t)-z)<=eps))throw Error('Multiple projection depths');
        covered=Math.max(covered,s.hi);
      }
      const hit:Point=[0,0,0];
      hit[u]=a[u]+du*t; hit[v]=a[v]+dv*t; hit[w]=z;
      const prev=out[out.length - 1];
      if(prev && Math.hypot(prev[u]-hit[u],prev[v]-hit[v])<=eps){
        if(Math.abs(prev[w]-z)>eps)throw Error('Discontinuous projection');
      }else out.push(hit);
    }
  }
  return out;
}
