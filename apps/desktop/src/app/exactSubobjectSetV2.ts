import type {KernelDisplayPickV2} from "./kernelReadProjectionV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
type Snapshot=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;

/** The two-face compatibility representation keeps an ordered prior face.
 * It is part of the selection, never permission to discard it on transform. */
export function exactSelectedComponentsV2(snapshot:Snapshot):readonly KernelDisplayPickV2[]{
  const body=snapshot.body?.intent==="subObject"?snapshot.body:undefined;
  const picks=[...(body?.previous?[body.previous]:[]),...(body?[body.pick]:[]),...(snapshot.subObjects??[])];
  return [...new Map(picks.map(p=>[JSON.stringify([p.bodyId,p.kind,p.id]),p])).values()];
}
