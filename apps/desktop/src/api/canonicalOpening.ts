import type {CanonicalBody, CanonicalReply, CanonicalTopology, OpenRectThroughRequest} from "./canonicalKernel";

type Cut = Extract<CanonicalReply,{ok:true}>;
type Point = CanonicalBody["vertices"][number]["point"];
type Ring = CanonicalTopology["faces"][number]["loops"][number];

function samePoint(a:Point,b:Point) {
  return Array.isArray(a) && Array.isArray(b) && a.length===3 && b.length===3 &&
    a.every((v,i)=>Number.isFinite(v) && v===b[i]);
}

/** Correlate an appended rectangle with a certified base, not merely any
 * valid two-hole body at the same placement. Rust still owns the geometry. */
export function matchesOpening(req:OpenRectThroughRequest, out:Cut) {
  const {body:before,shellId,faceId,localMin,localMax}=req;
  const {body:after,localTopology,triangleFaceIds}=out;
  if (shellId!==before.shell.id || !faceId || faceId!==before.shell.topFace ||
      faceId!==after.shell.topFace || ![localMin,localMax].every(p=>
        Array.isArray(p) && p.length===2 && p.every(Number.isFinite)) ||
      localMin[0]>=localMax[0] || localMin[1]>=localMax[1]) return false;
  const picked=before.faces.find(f=>f.id===faceId);
  if (!picked || ![1,2].includes(picked.loops.length)) return false;

  const allIds = new Set<string>([shellId]);
  function appended<T extends {id:string}>(old:T[],rows:T[],n:number,same:(a:T,b:T)=>boolean) {
    if (!Array.isArray(rows) || rows.length!==old.length+n) return;
    const byId = new Map<string,T>();
    for (const row of rows) {
      if (!row?.id || typeof row.id!=="string" || allIds.has(row.id)) return;
      allIds.add(row.id);
      byId.set(row.id,row);
    }
    return old.every(a=>{
      const b=byId.get(a.id);
      return !!b && same(a,b);
    }) ? byId : undefined;
  }

  // A disjoint through rectangle adds two sets of four corners, twelve
  // edges and their twin uses, two cap trims, and four reveal faces.
  const vertices=appended(before.vertices,after.vertices,8,(a,b)=>samePoint(a.point,b.point));
  const edges=appended(before.edges,after.edges,12,(a,b)=>a.start===b.start && a.end===b.end);
  const uses=appended(before.coedges,after.coedges,24,(a,b)=>
    a.edge===b.edge && a.reversed===b.reversed && a.next===b.next && a.twin===b.twin);
  const rims=appended(before.loops,after.loops,6,(a,b)=>a.first===b.first && a.inner===b.inner);
  const faces=appended(before.faces,after.faces,4,(a,b)=>
    Array.isArray(b.loops) && new Set(b.loops).size===b.loops.length && a.loops.every(id=>b.loops.includes(id)));
  if (!vertices || !edges || !uses || !rims || !faces) return false;

  const rendered=new Set(triangleFaceIds);
  if (new Set(after.shell.faces).size!==after.shell.faces.length || faces.size!==after.shell.faces.length ||
      !after.shell.faces.every(id=>faces.has(id) && rendered.has(id))) return false;

  const previousRims=new Set(before.loops.map(l=>l.id));
  const previousFaces=new Set(before.faces.map(f=>f.id));
  const claimed=new Set<string>();
  const claim=(id:string,inner:boolean)=>{
    if (previousRims.has(id) || rims.get(id)?.inner!==inner || claimed.has(id)) return false;
    claimed.add(id);
    return true;
  };
  const changed=new Map<string,string>();
  for (const f of before.faces) {
    const added=faces.get(f.id)!.loops.filter(id=>!f.loops.includes(id));
    if (!added.length) continue;
    if (added.length!==1 || !claim(added[0],true)) return false;
    changed.set(f.id,added[0]);
  }
  if (changed.size!==2 || !changed.has(faceId)) return false;
  for (const f of after.faces) {
    if (!previousFaces.has(f.id) && (f.loops.length!==1 || !claim(f.loops[0],false))) return false;
  }

  // Verify the claims against the graph's corner and edge records. Seam
  // and table order do not matter; differing coordinates or IDs do.
  const reported=(view:Ring,z:number,newLoop:boolean)=>{
    const rim=rims.get(view.loopId);
    if (!rim || rim.inner!==view.inner || view.corners.length<3) return false;
    const remaining=new Set(view.edgeIds);
    const corners=view.corners.slice();
    if (remaining.size!==corners.length) return false;
    let next=rim.first;
    do {
      const use=uses.get(next);
      const edge=use && edges.get(use.edge);
      const v=edge && vertices.get(use.reversed ? edge.end : edge.start);
      if (!use || !v || v.point[2]!==z || !remaining.delete(use.edge)) return false;
      const i=corners.findIndex(p=>samePoint(v.point,p));
      if (i<0) return false;
      corners.splice(i,1);
      next=use.next;
    } while (next!==rim.first);
    if (remaining.size || corners.length) return false;
    if (!newLoop) return true;

    const seen=new Set<number>();
    for (const [x,y] of view.corners) {
      if ((x!==localMin[0] && x!==localMax[0]) || (y!==localMin[1] && y!==localMax[1])) return false;
      seen.add(Number(x===localMax[0])+2*Number(y===localMax[1]));
    }
    return view.corners.length===4 && seen.size===4;
  };
  const height=before.vertices.reduce((h,v)=>Math.max(h,v.point[2]),0);
  if (!Number.isFinite(height) || height<=0) return false;
  for (const [id,added] of changed) {
    const members=new Set(faces.get(id)!.loops);
    const cap=localTopology.faces.find(f=>f.faceId===id);
    const z=id===faceId ? height : 0;
    if (!cap || cap.loops.length!==members.size ||
        !cap.loops.every(l=>members.delete(l.loopId) && reported(l,z,l.loopId===added))) return false;
  }
  return true;
}
