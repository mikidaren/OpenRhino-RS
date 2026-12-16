type ExactBoxEnvironment=Readonly<Record<string,string|undefined>>;

export function canonicalBoxOptIn(command:"serve"|"build",env:ExactBoxEnvironment):boolean {
  if(command==="serve") return env.VITE_TOMO_CANONICAL_BOX_EXPERIMENT==="1";
  if(env.VITE_TOMO_CANONICAL_BOX_BUILD!=="1") return false;
  if(env.VITE_CANONICAL_KERNEL!=="1")
    throw Error("VITE_TOMO_CANONICAL_BOX_BUILD=1 requires VITE_CANONICAL_KERNEL=1 and the built Rust WASM kernel.");
  return true;
}
