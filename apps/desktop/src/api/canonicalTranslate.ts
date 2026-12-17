import type { CanonicalBody, CanonicalPlane } from "./canonicalKernel";
import { sameResizePlane } from "./canonicalResize";

const xyz=["x","y","z"] as const;
const axes=["origin","x_axis","y_axis","normal"] as const;

function fields(a:object,b:object) {
  const keys=Object.keys(a);
  return keys.length===Object.keys(b).length && keys.every(k=>Object.prototype.hasOwnProperty.call(b,k));
}

function refs(a:readonly string[],b:readonly string[]) {
  if (!Array.isArray(b) || a.length!==b.length) return false;
  const ids=new Set(b);
  return ids.size===b.length && new Set(a).size===a.length && a.every(id=>ids.has(id));
}

function rows<T extends {id:string}>(a:readonly T[],b:readonly T[],same:(a:T,b:T)=>boolean) {
  if (!Array.isArray(b) || a.length!==b.length) return false;
  const byId=new Map(b.map(row=>[row?.id,row] as const));
  return byId.size===a.length && new Set(a.map(row=>row.id)).size===a.length && a.every(row=>{
    const next=byId.get(row.id);
    return !!next && fields(row,next) && same(row,next);
  });
}

/** A translation changes only the world origin of the same local B-Rep.
 * Valid Rust geometry at the requested place is not, by itself, a receipt. */
export function translateReceipt(before:CanonicalBody,delta:readonly [number,number,number]) {
  if (!Array.isArray(delta) || delta.length!==3 || !delta.every(Number.isFinite)) return;
  const {origin}=before.placement;
  const placement:CanonicalPlane={...before.placement,
    origin:{x:origin.x+delta[0],y:origin.y+delta[1],z:origin.z+delta[2]}};
  if (!xyz.every(k=>Number.isFinite(placement.origin[k])) || !xyz.some(k=>placement.origin[k]!==origin[k])) return;
  return {placement,matches(after:CanonicalBody) {
    return !!after && fields(before,after) && after.format===before.format &&
      fields(before.placement,after.placement) && sameResizePlane(placement,after.placement) &&
      axes.every(k=>fields(before.placement[k],after.placement[k])) &&
      fields(before.shell,after.shell) && before.shell.id===after.shell.id && before.shell.topFace===after.shell.topFace &&
      refs(before.shell.faces,after.shell.faces) &&
      rows(before.vertices,after.vertices,(a,b)=>Array.isArray(b.point) && b.point.length===3 &&
        a.point.every((v,i)=>v===b.point[i])) &&
      rows(before.edges,after.edges,(a,b)=>a.start===b.start && a.end===b.end) &&
      rows(before.coedges,after.coedges,(a,b)=>a.edge===b.edge && a.reversed===b.reversed &&
        a.next===b.next && a.twin===b.twin) &&
      rows(before.loops,after.loops,(a,b)=>a.first===b.first && a.inner===b.inner) &&
      rows(before.faces,after.faces,(a,b)=>refs(a.loops,b.loops));
  }};
}
