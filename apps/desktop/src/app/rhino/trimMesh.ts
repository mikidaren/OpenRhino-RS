import type { TriMeshData } from "../../types/blueprint";
import type { MeasurementUnit } from "../../core/measurement";
import { splitMesh, splitPlane } from "./splitMesh";

export const trimHelp = "Trim Axis=X Point=0,0,0 Keep=Positive (X/Y/Z; Positive/Negative).";

export function trimPlane(args:string,units:MeasurementUnit) {
  const fields=args.trim().replace(/\s*([=,])\s*/g,"$1").split(/\s+/);
  const keep=fields.findIndex(field=>/^keep=(positive|negative)$/i.test(field));
  if(fields.length!==3 || keep<0) throw Error(trimHelp);
  const side=fields[keep]!.toLowerCase()==="keep=positive" ? 0 : 1;
  try {
    return {plane:splitPlane(fields.filter((_,i)=>i!==keep).join(" "),units),side};
  } catch {
    throw Error(trimHelp);
  }
}

/** Clip only a certified independent mesh. Do not close the cut or present it as solid. */
export function trimMesh(source:TriMeshData,request:ReturnType<typeof trimPlane>):TriMeshData {
  const result=splitMesh(source,request.plane)[request.side]!;
  return {...result,name:source.name};
}
