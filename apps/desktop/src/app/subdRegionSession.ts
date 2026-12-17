import type { SubObjectSelection as Pick } from "../types/blueprint";
import type { SubDCage } from "../core/geometry/subd";
import { centroidPt,crossPt,normalizePt,subPt } from "../core/geometry/math";
import { subdPickTopology } from "../core/geometry/subdPickTopology";
import { selectSubDFacesToBoundary } from "../core/geometry/subdFaceRegions";

type Live = (id:string)=>SubDCage|undefined;
const stale = "SubD selection changed; pick the boundary faces again.";

/** Additive face flood, with no changes to the selected cages or their history. */
export class SubDRegionSession {
  readonly kind = "face";
  readonly sessionTag = "region" as const;
  private readonly added:Pick[]=[];
  private constructor(private readonly base:readonly Pick[],private readonly cages:Map<string,SubDCage>) {}

  static start(base:readonly Pick[], live:Live):SubDRegionSession|string {
    const cages=new Map<string,SubDCage>();
    for (const p of base) {
      const cage=cages.get(p.meshId) ?? live(p.meshId);
      const c=p.controlComponent;
      if (!cage || p.kind!=="face" || c?.kind!=="face" || !Number.isInteger(c.index) || !cage.faces[c.index]) return stale;
      cages.set(p.meshId,cage);
    }
    if (!cages.size) return "Preselect SubD boundary faces with Ctrl+Shift or SelFaceLoop first.";
    return new SubDRegionSession(base,cages);
  }

  private valid(live:Live) {
    for (const [id,cage] of this.cages) if (live(id)!==cage) return false;
    return true;
  }

  pick(seed:Pick, live:Live):string|undefined {
    const cage=this.cages.get(seed.meshId);
    if (!cage) return "Pick a region on a SubD with selected boundary faces.";
    if (!this.valid(live)) return stale;
    const region=selectSubDFacesToBoundary(this.cages,[...this.base,...this.added],seed,{requireBarrier:true});
    if (!region.ok) return region.error;
    const topology=subdPickTopology(cage);
    const batch:Pick[]=[];
    for (const {meshId,controlComponent} of region.added) {
      const index=controlComponent.index;
      const triangles=topology.faceTriangles[index];
      if (!triangles?.length) return "Cannot display this control face.";
      const points=cage.faces[index]!.map(v=>topology.points[v]!);
      const normal=normalizePt(crossPt(subPt(points[1]!,points[0]!),subPt(points[points.length-1]!,points[0]!)));
      batch.push({meshId,kind:"face",controlComponent,triangleIndices:triangles,vertexIndices:[],
        area:0,normal,centroid:centroidPt(points)});
    }
    for (const p of batch) this.added.push(p);
  }

  selection(stage:"preview"|"accept"|"cancel",live:Live):Pick[] {
    if (!this.valid(live)) {
      const remaining = new Set([...this.cages].filter(([id,cage])=>live(id)===cage).map(([id])=>id));
      return this.base.filter(p=>remaining.has(p.meshId));
    }
    return stage==="cancel" ? [...this.base] : [...this.base,...this.added];
  }
}
