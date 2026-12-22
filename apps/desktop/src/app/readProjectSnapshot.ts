import type {DocumentStore} from "./documentStore";
import type {Tomo3DProjectState} from "../core/projectIO";
/** Read live host state at the time of Save, not when the callback was bound.
 * Native library saves and ordinary file downloads use the same metadata. */
export function readProjectSnapshot<R extends Record<string,{readonly current:unknown}>>(
    snapshot:ReturnType<DocumentStore<unknown>["getSnapshot"]>,name:string,refs:R,
    derived:Pick<Tomo3DProjectState,"options"|"subdCages"|"historyLinks">) {
  const values=Object.fromEntries(Object.entries(refs).map(([k,v])=>[k,v.current])) as {[K in keyof R]:R[K]["current"]};
  return {...snapshot.exactRegistry?.projectBodies(),
    ...(snapshot.cadLineReferences.length?{cadLineReferences:snapshot.cadLineReferences}:{}),
    name,meshes:snapshot.sceneMeshes,curves:snapshot.sceneCurves,...values,...derived};
}
