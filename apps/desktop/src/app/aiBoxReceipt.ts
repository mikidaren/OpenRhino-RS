import { simpleBoxIntent } from "../ai/simpleBoxIntent";
import type { CanonicalBoxInput,CanonicalBoxPreview } from "./rhino/canonicalBox";
import { centeredCanonicalBox } from "./rhino/canonicalBoxInput";

export type AiBoxReceipt=Pick<CanonicalBoxPreview,"confirm"|"cancel">;
export type PrepareAiExactBox=(input:CanonicalBoxInput)=>Promise<AiBoxReceipt>;

export function aiExactBoxInput(prompt:string):CanonicalBoxInput|null {
  const intent=simpleBoxIntent(prompt);
  if(intent?.kind!=="ready") return null;
  const {width,depth,height}=intent.dimensions;
  return centeredCanonicalBox([width,depth,height]);
}
