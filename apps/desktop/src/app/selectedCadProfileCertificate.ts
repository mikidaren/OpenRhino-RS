import type {ExtrudeSelection} from "../ai/selectedExactExtrudeIntent";
import type {DrawingScope} from "./aiDrawingEvidence";

/** Read-only matching to an independently certified native imported profile. */
export function selectedCertificate(drawing:DrawingScope|null,selection:ExtrudeSelection) {
  if(!drawing || drawing.session!==selection.session || drawing.revision!==selection.revision)
    return {kind:"blocked",reason:"selection"} as const;
  const batch=drawing.batch?.session===drawing.session ? drawing.batch : null;
  if(batch && batch.units!=="declared") return {kind:"blocked",reason:"units"} as const;
  const [id]=drawing.curveIds;
  if(!id || drawing.curveIds.length!==1 || selection.ownerIds.length!==1 || selection.ownerIds[0]!==id)
    return {kind:"blocked",reason:"selection"} as const;
  // Only a real, imported, single authored LWPOLYLINE certificate binds a
  // live profile ID. Virtual LINE loops have no matching canonical source.
  const cert=batch?.profiles.get(id);
  const curve=selection.contour?.source;
  if(!batch || !cert || !curve || curve!==cert.curve || cert.evidence.entityId!==id || cert.evidence.lineRecords ||
      cert.members.length!==1 || cert.members[0]?.curve!==curve || drawing.unavailable.has(id) ||
      drawing.sceneCurves.filter(item=>item.id===id).length!==1 || !drawing.sceneCurves.includes(curve) ||
      curve.layer!==cert.evidence.layer || curve.kind!=="Polyline" || !curve.closed ||
      curve.points.length!==cert.world.length ||
      !curve.points.every((p,i)=>p.x===cert.world[i]![0]&&p.y===cert.world[i]![1]&&p.z===cert.world[i]![2]))
    return {kind:"blocked",reason:"source"} as const;
  return {kind:"certified",batch,cert,curveIds:drawing.curveIds} as const;
}
