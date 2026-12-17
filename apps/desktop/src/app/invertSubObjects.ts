import { centroidPt, crossPt, normalizePt, subPt } from "../core/geometry/math";
import { subdivisionEdgeKey, type SubDCage } from "../core/geometry/subdKey";
import { subdPickTopology } from "../core/geometry/subdPickTopology";
import type { SubObjectSelection as Pick } from "../types/blueprint";

/** Complement only the (owner, authored type) pairs that were selected.
 * All validation precedes publication. Render topology is for highlights only. */
export function invertSubObjects(picks: readonly Pick[], live: (id:string)=>SubDCage|undefined): Pick[] | string {
  if (!picks.length) return "Select authored SubD faces, edges or vertices first.";
  const groups = new Map<string, Map<Pick["kind"],Set<string>>>();
  for (const pick of picks) {
    const c = pick.controlComponent;
    if (!c || pick.kind !== c.kind || pick.chainSeed) return "Only confirmed SubD control components are supported.";
    const types = groups.get(pick.meshId) ?? new Map<Pick["kind"],Set<string>>();
    const ids = types.get(c.kind) ?? new Set<string>();
    ids.add(c.kind === "edge" ? subdivisionEdgeKey(...c.vertices) : String(c.index));
    types.set(c.kind,ids);
    groups.set(pick.meshId,types);
  }
  const out: Pick[] = [];
  for (const [meshId,types] of groups) {
    const cage = live(meshId);
    if (!cage) return "SubD unavailable, hidden or locked. Selection unchanged.";
    const topo = subdPickTopology(cage);
    const used = new Set(cage.faces.flat());
    const common = {meshId,area:0,normal:[0,0,1] as [number,number,number]};
    for (const [kind,ids] of types) {
      if (kind === "edge") {
        for (const [key,{edge,path}] of topo.edges) {
          if (ids.delete(key)) continue;
          if (!path.length) return "Cannot highlight a control edge.";
          out.push({...common,kind,controlComponent:{kind,vertices:[...edge]},triangleIndices:[],vertexIndices:[],
            centroid:path[Math.floor(path.length/2)]!,controlPath:path});
        }
      } else if (kind === "vertex") {
        for (let index=0; index<cage.vertices.length; index++) {
          if (!used.has(index) || ids.delete(String(index))) continue;
          const point = topo.points[index]!;
          out.push({...common,kind,controlComponent:{kind,index},triangleIndices:[],vertexIndices:[],
            centroid:point,controlPath:[point]});
        }
      } else {
        for (const [index,face] of cage.faces.entries()) {
          if (ids.delete(String(index))) continue;
          const triangles = topo.faceTriangles[index];
          if (!triangles?.length || face.length<3) return "Cannot highlight a control face.";
          const points = face.map(v=>topo.points[v]!);
          const normal = normalizePt(crossPt(subPt(points[1]!,points[0]!),subPt(points[points.length-1]!,points[0]!)));
          out.push({...common,kind,normal,controlComponent:{kind,index},triangleIndices:triangles,vertexIndices:[],
            centroid:centroidPt(points)});
        }
      }
      if (ids.size) return "SubD component no longer exists. Selection unchanged.";
    }
  }
  return out;
}
