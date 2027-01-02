const mutationKinds=["transform_batch","array_batch","remove_batch","undo","redo"] as const;
export type KernelMutationReceiptKindV2=typeof mutationKinds[number];

export function isKernelMutationReceiptKindV2(value:unknown):value is KernelMutationReceiptKindV2 {
  return mutationKinds.some(kind=>kind===value);
}
export function kernelMutationReceiptKindV2(command:unknown):KernelMutationReceiptKindV2|undefined {
  if(!command||typeof command!=="object")return;
  const type=(command as {type?:unknown}).type;
  if(isKernelMutationReceiptKindV2(type))return type;
}
export function preferredKernelMutationReceiptV2(command:unknown):KernelMutationReceiptKindV2|undefined {
  const kind=kernelMutationReceiptKindV2(command);
  if(!kind)return;
  // History can reverse a large edit even when the current selection is empty.
  if(kind==="undo"||kind==="redo")return kind;
  const {targets,outputs}=command as {targets?:unknown;outputs?:unknown};
  const roots=kind==="array_batch"?outputs:targets;
  if(Array.isArray(roots)&&roots.length>=256)return kind;
}
