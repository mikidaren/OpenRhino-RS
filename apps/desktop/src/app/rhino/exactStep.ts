import { isTauriRuntime } from "../../api/bridge";
import { exactTargets } from "./exactTargets";
import type { Host, previewSlot } from "./exactRequest";

/** The graph is the only export authority. Never derive a STEP file from a
 * viewport cache, accept a path, or fall through to ordinary mesh ExportSTEP. */
export async function exportExactStep(text:string, host:Pick<Host,"read"|"log">, slot:ReturnType<typeof previewSlot>) {
  const error=(message:string)=>host.log("error","ExactExportSTEP: "+message);
  if (isTauriRuntime()) return error("available in the Web editor only.");
  if (!/^ExactExportSTEP$/i.test(text)) return error("use ExactExportSTEP without arguments.");
  if (slot.occupied()) return error("finish or cancel the active exact command first.");

  const {registry,meshes,selection,session,revision}=host.read();
  const id=selection[0];
  const {source,owner,eligible}=exactTargets(registry,meshes,id);
  const usage="select one visible unlocked whole canonical solid.";
  if (!id || selection.length!==1 || !eligible || !source || owner?.archive.version!=="canonical")
    return error(usage);
  const body=owner.archive.body;
  const current=()=>{
    const s=host.read();
    return s.session===session && s.revision===revision && s.registry===registry && s.meshes===meshes &&
      s.selection===selection && s.selection.length===1 && s.selection[0]===id &&
      !s.face && !s.busy && !s.mixed && !s.curves.length && !s.curveSelection.length &&
      !s.locked.includes(id) && !s.hidden.includes(id) && !s.deleted.includes(id) &&
      s.layers.some(layer=>layer.name===source.layer && !layer.layerLocked && !layer.layerHidden);
  };
  if (!current()) return error(usage);

  const controller=new AbortController();
  const request=slot.start(current,()=>{},"direct","ExactExportSTEP",()=>controller.abort());
  try {
    const {runCanonical}=await import("../../api/canonicalKernel");
    if (!request.live()) return;
    const reply=await runCanonical({protocolVersion:1,unit:"m",op:"exportPlanarStep",body},controller.signal);
    if (!request.live()) return;
    if (!reply.ok) throw Error(reply.error);
    if (reply.shellId!==id) throw Error("mismatched solid.");
    const {downloadText}=await import("../../core/geometry/cadIo");
    if (!request.live()) return;
    downloadText("TOMO3D.step",reply.step,"model/step");
    host.log("result","ExactExportSTEP: requested TOMO3D.step download (AP214, mm).");
  } catch (e) {
    if (request.live()) error(e instanceof Error ? e.message : String(e));
  } finally {
    request.dismiss();
  }
}
