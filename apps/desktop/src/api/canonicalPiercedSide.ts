import type {CanonicalBody} from "./canonicalKernel";

type Point=CanonicalBody["vertices"][number]["point"];
const tolerance=1e-9;

function rectangle(points:Point[]|undefined) {
  if (!Array.isArray(points) || points.length!==4) return;
  if (points.some(p => !Array.isArray(p) || p.length !== 3 || !p.every(Number.isFinite))) return;
  const lo=[Math.min(...points.map(p=>p[0])),Math.min(...points.map(p=>p[1]))];
  const hi=[Math.max(...points.map(p=>p[0])),Math.max(...points.map(p=>p[1]))];
  if (hi.some((v,k)=>!(v>lo[k]!))) return;
  const bits=points.map(p=>{
    if ((p[0]!==lo[0] && p[0]!==hi[0]) || (p[1]!==lo[1] && p[1]!==hi[1])) return -1;
    return Number(p[0]===hi[0])+2*Number(p[1]===hi[1]);
  });
  if (new Set(bits).size!==4 || bits.some((b,i)=>{
    const step=b^bits[(i+1)%4]!;
    return b<0 || (step!==1 && step!==2);
  })) return;
  return {lo,hi};
}

/** The before body is Rust-certified. Correlate the chosen exterior quad
 * with the trimmed cap, not with face names or tessellated coordinates. */
export function piercedSideReceipt(body:CanonicalBody,faceId:string,distance:number) {
  if (!body || typeof body !== "object" || typeof faceId !== "string" || !faceId) return;
  if (!Number.isFinite(distance) || Math.abs(distance)<=tolerance) return;
  if (!Array.isArray(body.vertices) || !Array.isArray(body.faces) || !Array.isArray(body.loops) ||
      !Array.isArray(body.edges) || !Array.isArray(body.coedges) || !body.shell || !Array.isArray(body.shell.faces)) return;
  if (body.vertices.length!==16 || body.faces.length!==10 || body.loops.length!==12) return;
  if (!body.vertices.every(v=>v && typeof v.id === "string" && Array.isArray(v.point) && v.point.length===3 && v.point.every(Number.isFinite))) return;
  if (!body.edges.every(e=>e && typeof e.id === "string" && typeof e.start === "string" && typeof e.end === "string")) return;
  if (!body.coedges.every(c=>c && typeof c.id === "string" && typeof c.edge === "string")) return;
  if (!body.loops.every(l=>l && typeof l.id === "string")) return;
  if (!body.faces.every(f=>f && typeof f.id === "string" && Array.isArray(f.loops))) return;
  if (!body.shell.faces.every(id=>typeof id === "string")) return;
  const vertices=new Map(body.vertices.map(v=>[v.id,v.point]));
  const edges=new Map(body.edges.map(e=>[e.id,e]));
  const coedges=new Map(body.coedges.map(c=>[c.id,c]));
  const loops=new Map(body.loops.map(r=>[r.id,r]));
  const read=(rimId:string,inner:boolean)=>{
    const rim=loops.get(rimId);
    if (rim?.inner!==inner) return;
    const points:Point[]=[];
    let useId=rim.first, first:string|undefined, last:string|undefined;
    const seen=new Set<string>();
    for (let i=0;i<4;i++) {
      const use=coedges.get(useId), edge=use && edges.get(use.edge);
      if (!use || !edge || seen.has(useId)) return;
      seen.add(useId);
      const [u,v]=use.reversed?[edge.end,edge.start]:[edge.start,edge.end];
      const point=vertices.get(u);
      if (!point || (last!==undefined && last!==u)) return;
      first??=u;
      last=v;
      points.push(point);
      useId=use.next;
    }
    return first===last && useId===rim.first ? points : undefined;
  };
  const top=body.faces.find(f=>f.id===body.shell.topFace);
  const side=body.faces.find(f=>f.id===faceId);
  if (!top || top.loops.length!==2 || !side || side.loops.length!==1 ||
      !body.shell.faces.includes(faceId)) return;
  const outerId=top.loops.find(id=>loops.get(id)?.inner===false);
  const holeId=top.loops.find(id=>loops.get(id)?.inner===true);
  if (!outerId || !holeId) return;
  const outerRing=read(outerId,false);
  const outer=rectangle(outerRing), hole=rectangle(read(holeId,true)), sideRing=read(side.loops[0]!,false);
  if (!outer || !hole || !sideRing) return;
  const height=outerRing![0]![2];
  const check=(axis:0|1,upper:boolean)=>{
    const level=(upper?outer.hi:outer.lo)[axis]!;
    const perpendicular=1-axis;
    const codes=sideRing.map(p=>{
      if (p[axis]!==level || (p[2]!==0 && p[2]!==height) ||
          (p[perpendicular]!==outer.lo[perpendicular] && p[perpendicular]!==outer.hi[perpendicular])) return -1;
      return Number(p[2]===height)+2*Number(p[perpendicular]===outer.hi[perpendicular]);
    });
    if (codes.includes(-1) || new Set(codes).size!==4) return;
    const sign=upper?1:-1, next=level+sign*distance;
    const gap=sign*(next-(upper?hole.hi:hole.lo)[axis]!);
    const span=Math.hypot(next-(upper?outer.lo:outer.hi)[axis]!,
      outer.hi[perpendicular]!-outer.lo[perpendicular]!);
    if (!Number.isFinite(next) || !Number.isFinite(gap) ||
        gap<=Math.max(tolerance,128*Number.EPSILON*span) ||
        Math.abs(sign*(next-level)-distance)>tolerance) return;
    return {axis,level,next};
  };
  return check(0,false)??check(0,true)??check(1,false)??check(1,true);
}