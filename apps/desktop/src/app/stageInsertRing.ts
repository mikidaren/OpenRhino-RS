import { parseModelLength, type MeasurementUnit } from "../core/measurement";
import { subdivisionEdgeKey, type SubDCage } from "../core/geometry/subdKey";
import { insertSubDEdgeRing } from "../core/geometry/subdInsertEdge";
import { subdPickTopology } from "../core/geometry/subdPickTopology";
import type { SubObjectSelection } from "../types/blueprint";

const fail=(message:string)=>({ok:false as const,message:"InsertEdge: "+message});

/** Automatic full ring (not Knife's point-by-point strip). Selection is rebuilt
 * from the new cage before the caller publishes a single undoable change. */
export function stageInsertRing(options:Record<string,string>,
  picks:readonly Pick<SubObjectSelection,"meshId"|"controlComponent">[],
  cages:ReadonlyMap<string,SubDCage>, units:MeasurementUnit) {
  const id=picks[0]?.meshId;
  const cage=id && cages.get(id);
  if(!id || !cage || picks.some(p=>p.meshId!==id || p.controlComponent?.kind!=="edge"))
    return fail("Select control edges on one editable SubD.");
  const edges=picks.flatMap(p=>p.controlComponent?.kind==="edge"?[p.controlComponent.vertices]:[]);
  const args=new Map(Object.entries(options).map(([k,v])=>[k.toLowerCase(),v.trim().toLowerCase()]));
  const mode=args.get("offsetmode") ?? "proportional";
  if ((args.get("type") ?? "ring")!=="ring" || (args.get("mode") ?? "full")!=="full" ||
      !["absolute","proportional"].includes(mode) ||
      [...args.keys()].some(k=>!["type","mode","offsetmode","offset","ratio"].includes(k)))
    return fail("Only Type=Ring Mode=Full with Proportional or Absolute offset is supported.");
  if (args.has("ratio") && (args.get("offset") || mode==="absolute")) return fail("Specify a single Offset.");
  const raw=args.get("ratio") ?? args.get("offset") ?? "";
  const distance=parseModelLength(raw,units);
  if (mode==="absolute" && !(distance && distance>0))
    return fail("Specify a positive length, e.g. OffsetMode=Absolute Offset=100mm.");
  if (mode==="proportional" && raw && !/^[+]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/.test(raw))
    return fail("Proportional Offset must be a unitless fraction.");
  const result=insertSubDEdgeRing(cage,edges[0]!,mode==="absolute" ? {distance:distance!} : Number(raw||".5"),edges);
  if (!result.ok) return fail(result.error);
  const topo=subdPickTopology(result.cage);
  const postSelection:SubObjectSelection[]=[];
  for (const pair of result.insertedEdges) {
    const item=topo.edges.get(subdivisionEdgeKey(...pair));
    if (!item?.path.length) return fail("Cannot resolve the inserted edge.");
    postSelection.push({meshId:id,kind:"edge",controlComponent:{kind:"edge",vertices:[...item.edge]},
      controlPath:item.path,centroid:item.path[Math.floor(item.path.length/2)]!,
      triangleIndices:[],vertexIndices:[],area:0,normal:[0,0,1]});
  }
  const nextCages=new Map(cages);
  nextCages.set(id,result.cage);
  return {ok:true as const,nextCages,touched:new Set([id]),changed:postSelection.length,postSelection};
}
