import { simpleBoxIntent } from "../ai/simpleBoxIntent";
import { createPrimitiveMesh } from "../core/geometry/localOps";
import type { TriMeshData } from "../types/blueprint";
import { createAiEditTransaction } from "./aiEditTransaction";

export type AiBoxReceipt = Readonly<{
  layer: string;
  cancel: () => void;
  confirm: () => boolean;
}>;

type Scope = Readonly<{session: object; revision: number; layer: string}>;

/** A natural-language, explicitly dimensioned box has no selected target.
 * Its destination is instead bound to the live project, revision and layer. */
export function prepareAiBoxReceipt(
  prompt: string, read: () => Scope | null, publish: (mesh: TriMeshData, layer: string) => boolean,
): AiBoxReceipt | null {
  const intent = simpleBoxIntent(prompt);
  if (intent?.kind !== "ready") return null;
  const {width,depth,height} = intent.dimensions;
  if (![width,depth,height].every(d=>Math.fround(d/2)>0 && Number.isFinite(Math.fround(d/2))) ||
      !Number.isFinite(width*depth*height) || width*depth*height===0) return null;
  const scope=read();
  if (!scope) return null;
  const tx=createAiEditTransaction({
    readBinding:()=>{
      const live=read();
      return live && {session:live.session,revision:live.revision,targetIds:[live.layer]};
    },
    readDraft:()=>null,
    commit:(mesh:TriMeshData)=>publish(mesh,scope.layer),
  });
  const plan=tx.begin()?.prepare(()=>{
    const mesh=createPrimitiveMesh("box", {width,depth,height});
    return {preview:"explicit local box",patch:mesh};
  });
  if (!plan?.ok) return null;
  return {layer:scope.layer,cancel:tx.invalidate,confirm:()=>tx.confirm(plan.ticket).ok};
}
