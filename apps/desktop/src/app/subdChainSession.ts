import type { SubObjectSelection as Pick } from "../types/blueprint";
import { subdivisionEdgeKey, type SubDCage } from "../core/geometry/subd";
import { selectSubDEdgeChain } from "../core/geometry/subdEdgeSelection";
import { subdPickTopology, type ControlEdge } from "../core/geometry/subdPickTopology";

type LiveCage = (id:string) => SubDCage | undefined;
const key = (id:string, edge:ControlEdge) => JSON.stringify([id,subdivisionEdgeKey(...edge)]);

/** Each bright seed owns one group. Never derive editable IDs from display triangles. */
export class SubDChainSession {
  private readonly groups = new Map<string,Pick[]>();
  private readonly snapshot: Map<string,SubDCage>;
  constructor(private readonly mode:"loop"|"ring", private readonly base:readonly Pick[], cages:ReadonlyMap<string,SubDCage>) {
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
    const result = selectSubDEdgeChain(cage,edge,this.mode);
    if (!result.ok) return result.error;
    const topology = subdPickTopology(cage);
    const group: Pick[] = [];
    for (const pair of result.edges) {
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
    const edges = new Map<string,Pick>();
    const other: Pick[] = [];
    const add = (p:Pick) => {
      if (p.controlComponent?.kind!=="edge") { other.push(p); return; }
      const id = key(p.meshId,p.controlComponent.vertices);
      edges.set(id,stage==="preview" && this.groups.has(id) ? {...p,chainSeed:true} : p);
    };
    base.forEach(add);
    for (const group of this.groups.values()) if (keep(group[0]!)) group.forEach(add);
    return other.concat([...edges.values()]);
  }
}
