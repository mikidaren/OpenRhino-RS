import type {CanonicalBody} from "./canonicalKernel";

const axes=[0,1,2] as const;
const tolerance=1e-9;
type Axis=typeof axes[number];
type Side={axis:0|1; level:number; next:number};
type Support={axis:Axis;upper:boolean};

const bit=(corner:number,axis:Axis)=>(corner>>axis)&1;

/** Recognize the six oriented rectangular supports of the returned graph
 * family. A face name, a world axis, or four arbitrary corners are not evidence. */
function orientedBoxSupport(body:CanonicalBody,faceId:string) {
  if (!body || typeof body !== "object" || typeof faceId !== "string" || !faceId) return;
  const {vertices,edges,coedges,loops,faces,shell}=body;
  if (!Array.isArray(vertices) || !Array.isArray(edges) || !Array.isArray(coedges) ||
      !Array.isArray(loops) || !Array.isArray(faces) || !shell || !Array.isArray(shell.faces)) return;
  if (vertices.length!==8 || edges.length!==12 || coedges.length!==24 || loops.length!==6 ||
      faces.length!==6 || shell.faces.length!==6 || new Set(shell.faces).size!==6 ||
      !vertices.every(v=>v && typeof v.id === "string" && Array.isArray(v.point) && v.point.length===3 && v.point.every(Number.isFinite)) ||
      !edges.every(e=>e && typeof e.id === "string") ||
      !coedges.every(c=>c && typeof c.id === "string" && typeof c.edge === "string" && typeof c.twin === "string" && typeof c.next === "string") ||
      !loops.every(l=>l && typeof l.id === "string") ||
      !faces.every(f=>f && typeof f.id === "string" && Array.isArray(f.loops)) ||
      !shell.faces.every(id=>typeof id === "string")) return;
  const lo=axes.map(k=>Math.min(...vertices.map(v=>v.point[k])));
  const hi=axes.map(k=>Math.max(...vertices.map(v=>v.point[k])));
  const codes=new Map<string,number>();
  for (const v of vertices) {
    let code=0;
    for (const k of axes) {
      if (v.point[k]===hi[k]) code|=1<<k;
      else if (v.point[k]!==lo[k]) return;
    }
    codes.set(v.id,code);
  }
  if (codes.size!==8 || new Set(codes.values()).size!==8) return;
  const edgeById=new Map(edges.map(e=>[e.id,e]));
  const coedgeById=new Map(coedges.map(c=>[c.id,c]));
  const loopById=new Map(loops.map(l=>[l.id,l]));
  if (edgeById.size!==12 || coedgeById.size!==24 || loopById.size!==6) return;

  const used=new Set<string>();
  const visitedFaces=new Set<string>();
  let supports=0;
  let selected:Support|undefined;
  for (const face of faces) {
    if (!shell.faces.includes(face.id) || visitedFaces.has(face.id) || face.loops.length!==1) return;
    visitedFaces.add(face.id);
    const rim=loopById.get(face.loops[0]!);
    if (!rim || rim.inner) return;
    const corners:number[]=[];
    let useId=rim.first;
    let first:string|undefined, last:string|undefined;
    for (let turn=0;turn<4;turn++) {
      const use=coedgeById.get(useId);
      const edge=use && edgeById.get(use.edge);
      const twin=use && coedgeById.get(use.twin);
      if (!use || !edge || !twin || used.has(useId) || twin.twin!==useId ||
          twin.edge!==use.edge || twin.reversed===use.reversed) return;
      used.add(useId);
      const [start,end]=use.reversed ? [edge.end,edge.start] : [edge.start,edge.end];
      if (last!==undefined && start!==last) return;
      first??=start;
      last=end;
      const code=codes.get(start);
      if (code===undefined) return;
      corners.push(code);
      useId=use.next;
    }
    if (useId!==rim.first || first!==last || new Set(corners).size!==4) return;
    if (!corners.every((c,i)=>{
      const delta=c^corners[(i+1)%4]!;
      return delta===1 || delta===2 || delta===4;
    })) return;
    const [a,b,c]=corners as [number,number,number,number];
    const axis=axes.find(k=>corners.every(v=>bit(v,k)===bit(a,k)));
    if (axis===undefined) return;
    const u=((axis+1)%3) as Axis, v=((axis+2)%3) as Axis;
    const normal=(bit(b,u)-bit(a,u))*(bit(c,v)-bit(b,v))-(bit(b,v)-bit(a,v))*(bit(c,u)-bit(b,u));
    const upper=bit(a,axis)!==0;
    if (normal!==(upper?1:-1)) return;
    const slot=1<<(2*axis+Number(upper));
    if (supports&slot) return;
    supports|=slot;
    if (face.id===faceId) selected={axis,upper};
  }
  if (!selected || supports!==0b111111 || used.size!==24) return;
  const {axis,upper}=selected;
  return {axis,upper,level:(upper?hi:lo)[axis]!,opposite:(upper?lo:hi)[axis]!};
}

/** Read-only support lookup; both selection and resize use the same oriented rings. */
export function boxFaceSupport(body:CanonicalBody,faceId:string):Readonly<Support>|undefined {
  const support=orientedBoxSupport(body,faceId);
  if (support) return {axis:support.axis,upper:support.upper};
}

export function boxSideReceipt(body:CanonicalBody,faceId:string,distance:number):Side|undefined {
  if (typeof faceId !== "string" || !faceId || !Number.isFinite(distance) || Math.abs(distance)<=tolerance) return;
  const support=orientedBoxSupport(body,faceId);
  if (!support || support.axis===2) return;
  const {axis,upper,level,opposite}=support;
  const sign=upper?1:-1;
  const next=level+sign*distance, gap=sign*(next-opposite);
  if (!Number.isFinite(next) || !Number.isFinite(gap) || gap<=tolerance ||
      Math.abs(sign*(next-level)-distance)>tolerance) return;
  return {axis,level,next};
}