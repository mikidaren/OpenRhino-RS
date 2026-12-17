import { centroidPt, crossPt, normalizePt, subPt } from "../core/geometry/math";
import { selectSubDFaceLoop } from "../core/geometry/subdFaceLoop";
import type { SubObjectSelection as Pick } from "../types/blueprint";
import { subdivisionEdgeKey, type SubDCage } from "../core/geometry/subdKey";
import { selectSubDEdgeChain } from "../core/geometry/subdEdgeSelection";
import { subdPickTopology, type ControlEdge } from "../core/geometry/subdPickTopology";

type LiveCage = (id:string) => SubDCage | undefined;
const key = (id:string, edge:ControlEdge) => JSON.stringify([id,subdivisionEdgeKey(...edge)]);

/** Each bright seed owns one group. Never derive editable IDs from display triangles. */
export class SubDChainSession {
  private readonly groups = new Map<string,Pick[]>();
  private readonly snapshot: Map<string,SubDCage>;
  readonly sessionTag = "chain" as const;
  get kind() { return this.mode==="face" ? "face" : "edge"; }
  constructor(private readonly mode:"loop"|"ring"|"face", private readonly base:readonly Pick[], cages:ReadonlyMap<string,SubDCage>) {
    this.snapshot = new Map(cages);
  }
  pick(meshId:string, edge:ControlEdge, subtract:boolean, live:LiveCage): string | undefined {
    const cage = live(meshId);
    if (!cage || this.snapshot.get(meshId)!==cage) return "SubD is unavailable or changed.";
    const seed = key(meshId,edge);
    if (subtract) {
      if (!this.groups.delete(seed)) return "Ctrl-click a highlighted seed to remove its group.";
      return;
    }
    if (this.groups.has(seed)) return;
    const result = this.mode==="face" ? selectSubDFaceLoop(cage,edge) : { ...selectSubDEdgeChain(cage,edge,this.mode), faces:undefined };
    if (!result.ok) return result.error;
    const topology = subdPickTopology(cage);
    const group: Pick[] = [];
    if (result.faces) {
      for (const index of result.faces) {
        const triangles = topology.faceTriangles[index];
        if (!triangles?.length) return "Cannot display this control face.";
        const points = cage.faces[index]!.map(v=>topology.points[v]!);
        const normal = normalizePt(crossPt(subPt(points[2]!,points[0]!),subPt(points[3]!,points[1]!)));
        group.push({
          meshId, kind:"face", triangleIndices:triangles, vertexIndices:[], area:0, normal,
          centroid:centroidPt(points), controlComponent:{kind:"face",index},
        });
      }
    }
    // A face strip draws its seed only during preview. Never commit it as an edge.
    for (const pair of this.mode==="face" ? [edge] : result.edges) {
      const item = topology.edges.get(subdivisionEdgeKey(...pair));
      if (!item?.path.length) return "Cannot display this control edge.";
      group.push({
        meshId, kind:"edge", triangleIndices:[], vertexIndices:[], area:0, normal:[0,0,1],
        centroid:item.path[Math.floor(item.path.length/2)]!, controlPath:item.path,
        controlComponent:{kind:"edge",vertices:[...item.edge]},
      });
    }
    this.groups.set(seed,group);
  }
  selection(stage:"preview"|"accept"|"cancel", live:LiveCage): Pick[] {
    const available = new Map<string,boolean>();
    const keep = (p:Pick) => {
      if (!available.has(p.meshId)) {
        const cage = live(p.meshId);
        available.set(p.meshId, !!cage && cage===this.snapshot.get(p.meshId));
      }
      return available.get(p.meshId);
    };
    const base = this.base.filter(keep);
    if (stage==="cancel") return base;
    const faces = new Map<string,Pick>();
    const edges = new Map<string,Pick>();
    const other: Pick[] = [];
    const add = (p:Pick) => {
      if (p.controlComponent?.kind==="face" && this.mode==="face") {
        faces.set(JSON.stringify([p.meshId,p.controlComponent.index]),p); return;
      }
      if (p.controlComponent?.kind!=="edge") { other.push(p); return; }
      const id = key(p.meshId,p.controlComponent.vertices);
      edges.set(id,stage==="preview" && this.groups.has(id) ? {...p,chainSeed:true} : p);
    };
    base.forEach(add);
    for (const group of this.groups.values()) {
      if (!keep(group[0]!)) continue;
      for (const p of group) {
        if (this.mode==="face" && p.kind==="edge" && stage!=="preview") continue;
        add(p);
      }
    }
    return other.concat([...faces.values()], [...edges.values()]);
  }
}
