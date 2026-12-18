type ExactBoxEnvironment=Readonly<Record<string,string|undefined>>;

export function canonicalBoxOptIn(command:"serve"|"build",env:ExactBoxEnvironment):boolean {
  return command==="serve" && env.VITE_TOMO_CANONICAL_BOX_EXPERIMENT==="1";
}
