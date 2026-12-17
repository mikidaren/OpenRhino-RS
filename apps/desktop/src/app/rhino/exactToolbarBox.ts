import type {CanonicalBoxInput,CanonicalBoxPreview} from "./canonicalBox";

export async function finishExactBox(
  input:CanonicalBoxInput, current:()=>boolean,
  prepare:(input:CanonicalBoxInput)=>Promise<CanonicalBoxPreview>,
  log:(kind:"info"|"error"|"result",message:string)=>void, onToolbarCommitted?:()=>void,
) {
  try {
    const receipt=await prepare(input);
    if (!current()) {receipt.cancel();return;}
    if (!receipt.confirm()) {
      log("info",onToolbarCommitted?"Exact Box expired. No geometry was created.":"Exact Box preview expired. No box was created.");return;
    }
    onToolbarCommitted?.();
    log("result","Created canonical Box. "+receipt.message+".");
  } catch(error) {
    if (!onToolbarCommitted) log("error",error instanceof Error?error.message:"Exact Box is unavailable. No box was created.");
    else if(current())log("error",error instanceof Error?error.message+" No geometry was created.":"Exact Box failed. No geometry was created.");
  }
}

type WholeSelection = readonly [meshes:readonly string[],curves:readonly string[]];

/** Palette provenance, old-command repeat barrier, and publication lease are independent of the picker UI. */
export function createToolbarBoxInteraction<T extends object>(last:{current:T|null}) {
  let revision=0,pending:object|null=null;
  let repeat:{intent:T;restart:()=>void}|null=null;
  return {
    begin(intent:T,restart:()=>void) {
      // Palette dispatch is a command attempt, just like parsed dispatch. Bare typed Box is a different route.
      last.current=intent;
      repeat={intent,restart};
      return ++revision;
    },
    revision:()=>revision,
    invalidate:()=>{revision++;},
    isPending:()=>pending!==null,
    repeatIfCurrent() {
      if (pending) return true;
      if (!repeat || last.current!==repeat.intent) return false;
      repeat.restart();
      return true;
    },
    retire(job:object,read:()=>WholeSelection,eligible:()=>boolean) {
      const [meshes,curves]=read();
      pending=job;
      return ()=>{
        const [nextMeshes,nextCurves]=read();
        // A genuine repick/clear replaces its selection snapshot even when geometry revision is unchanged.
        return pending===job && eligible() && meshes===nextMeshes && curves===nextCurves;
      };
    },
    settled(job:object) { if (pending===job) pending=null; },
  };
}
