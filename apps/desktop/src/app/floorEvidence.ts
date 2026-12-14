import { lookupDimension } from "../cad/tomoCad";
import { validBoxRecord, type BoxRecord } from "./boxBatch";

type SourceKey = {sourceId:string; revision:string};
type ApprovedFloor = SourceKey & BoxRecord & {decision:"approved"; units:"mm"; handles:readonly [string,string,string]};

/** Developer experiment. Both the source snapshot and the human decision (including
 * world placement and X/Y/Z handle mapping) must come from trusted host state,
 * never a model payload. Verify lengths only; no placement or approval inference. */
export function resolveFloorBounds(source:SourceKey & {dxf:string}, approved:ApprovedFloor) {
  const {sourceId,revision,dxf}=source;
  const {name,min,max,handles}=approved;
  const box={name,min,max};
  if(approved.decision!=="approved" || Object.keys(approved).length!==8 ||
     !sourceId.trim() || approved.sourceId!==sourceId || approved.revision!==revision ||
     approved.units!=="mm" || !validBoxRecord(box) || !Array.isArray(handles) || handles.length!==3) return null;
  const seen=new Set<string>();
  try {
    for(const [axis,handle] of handles.entries()) {
      const row=lookupDimension(dxf,revision,handle);
      const key=row.handle?.toUpperCase().replace(/^0+/,"");
      if(!key || seen.has(key) || row.kind!=="aligned" || row.units.status!=="declared" ||
         row.units.raw!=="4" || row.text1.mode!=="default" ||
         row.measurement42.status!=="declared") return null;
      seen.add(key);
      // Conservative integer, axial witness. Drawing axes need not be model axes.
      const span=max[axis]-min[axis];
      const values=[row.measurement42.raw,...row.wcs13,...row.wcs14];
      if(values.some(v=>!v || !/^-?\d+(?:\.0+)?$/.test(v) || !Number.isSafeInteger(Number(v)))) return null;
      const delta=row.wcs13.map((v,i)=>Math.abs(Number(v)-Number(row.wcs14[i]))).filter(Boolean);
      if(Number(row.measurement42.raw)!==span || delta.length!==1 || delta[0]!==span) return null;
    }
  } catch { return null; }
  return {units:approved.units,box:{name,min:[...min] as const,max:[...max] as const},provenance:{sourceId,revision,handles:[...handles]}};
}
