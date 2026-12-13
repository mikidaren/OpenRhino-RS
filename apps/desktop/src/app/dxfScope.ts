import type {CurveData,TriMeshData} from "../types/blueprint";

// Only pass authored document arrays. Never resolve against result/preview overlays.
export function dxfScope(sceneMeshes:TriMeshData[], sceneCurves:CurveData[], deleted:string[],
  meshIds:string[], curveIds:string[], mode:"auto"|"selected"|"all", hidden:string[]=[], locked:string[]=[],
  unavailableCurves:string[]=[]) {
  const selectedOnly=mode==="selected" || (mode==="auto" && (meshIds.length>0 || curveIds.length>0));
  const selectedMeshes=new Set(meshIds), selectedCurves=new Set(curveIds);
  const skip=new Set([...deleted,...hidden,...(selectedOnly?locked:[])]);
  const blockedCurves=new Set(unavailableCurves);
  const meshes=sceneMeshes.filter(m=>!skip.has(m.id) && (!selectedOnly || selectedMeshes.has(m.id)));
  const curves=sceneCurves.filter(c=>!selectedOnly || (!!c.id && !blockedCurves.has(c.id) && selectedCurves.has(c.id)));
  if(selectedOnly && !meshes.length && !curves.length) return null;
  return {meshes,curves,selectedOnly};
}

export function selectedOption(raw:string|undefined, fallback:"auto"|"all") {
  if(raw===undefined) return fallback;
  if(/^(yes|true|1)$/i.test(raw.trim())) return "selected";
  if(/^(no|false|0)$/i.test(raw.trim())) return "all";
  return null;
}
