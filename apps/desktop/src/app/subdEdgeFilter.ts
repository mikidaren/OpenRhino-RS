import type { SubDCage } from "../core/geometry/subd";
import { classifySubDEdges, selectSubDEdges, subDEdgeTypes, type SubDEdgeType } from "../core/geometry/subdEdgeTypes";
import { subdPickEdge, subdPickTopology } from "../core/geometry/subdPickTopology";
import type { SubObjectSelection } from "../types/blueprint";

export function parseEdgeFlags(raw:string) {
  const values=new Map<SubDEdgeType,boolean>();
  if (!raw.trim()) return null;
  for (const token of raw.trim().replace(/\s*=\s*/g,"=").split(/\s+/)) {
    const match=/^([a-z]+)=(yes|no)$/i.exec(token);
    const key=subDEdgeTypes.find(t=>t.toLowerCase()===match?.[1]?.toLowerCase());
    if (!match || !key || values.has(key)) throw Error("Specify Smooth, Weighted, Crease or Boundary once each with Yes/No.");
    values.set(key,match[2]!.toLowerCase()==="yes");
  }
  return [...values.keys()].filter(k=>values.get(k));
}

export function edgeFilterSnapshot(cages:ReadonlyMap<string,SubDCage>) {
  const report=classifySubDEdges([...cages.keys()],cages);
  if (!report.ok) throw Error(report.error);
  return {
    report,
    counts:report.available.map(t=>t+": "+report.counts[t]).join(" · "),
    matches(live:(id:string)=>SubDCage|undefined){
      for (const [id,c] of cages) if (live(id)!==c) return false;
      return true;
    },
    picks(enabled:SubDEdgeType[]):SubObjectSelection[]{
      return selectSubDEdges(report,enabled).map(({meshId,controlComponent})=>{
        const path=subdPickEdge(subdPickTopology(cages.get(meshId)!),...controlComponent.vertices)?.path;
        if (!path?.length) throw Error("Missing control edge display path.");
        return {meshId,controlComponent,kind:"edge",triangleIndices:[],vertexIndices:[],
          area:0,normal:[0,0,1],centroid:path[Math.floor(path.length/2)]!,controlPath:path};
      });
    },
  };
}
