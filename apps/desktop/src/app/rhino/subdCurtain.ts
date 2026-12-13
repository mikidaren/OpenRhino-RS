import type { Cache } from "../../core/geometry/subdTraceCache";
import {parseModelLength,type MeasurementUnit} from "../../core/measurement";
import type { SubObjectSelection } from "../../types/blueprint";
import type { SubDCage } from "../../core/geometry/subd";
import { boundaryCurtain } from "../../core/geometry/subdBoundaryCurtain";

type Picked = Pick<SubObjectSelection,"meshId"|"controlComponent">;

// Explicit Web extension, no default elevation or whole-object fallback.
export function subDCurtain(raw:string, picks:readonly Picked[], source:SubDCage|undefined, units:MeasurementUnit="m", cache?:Cache) {
  const fields = new Map<string,string>();
  for (const arg of raw.trim().replace(/\s*=\s*/g,"=").split(/\s+/).filter(Boolean)) {
    const [key,value,extra]=arg.toLowerCase().split("=");
    if (!["basez","mode"].includes(key) || !value || extra!==undefined || fields.has(key))
      throw Error("Use BaseZ=<elevation> [Mode=Panels|SmoothLoop]");
    fields.set(key,value);
  }
  const baseZ=parseModelLength(fields.get("basez") ?? "",units);
  if (baseZ===null) throw Error("Explicit BaseZ=<elevation> required (document units or m/mm/cm/ft/in)");
  const mode=fields.get("mode") ?? "panels";
  if (mode!=="panels" && mode!=="smoothloop") throw Error("Mode=Panels or SmoothLoop");
  if (!source || !picks.length) throw Error("Select naked control edges on one editable SubD");
  const edges=picks.map(({meshId,controlComponent:c})=>{
    if (meshId!==picks[0].meshId || c?.kind!=="edge")
      throw Error("Select only edges of one editable SubD");
    return c.vertices;
  });
  return boundaryCurtain(source,edges,mode==="panels" ? "displayPanels" : "smoothLoop",baseZ,cache);
}
