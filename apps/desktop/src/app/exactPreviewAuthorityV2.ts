import {useRef} from "react";

/** A live host ref whose version survives restoring a previously used value.
 * Read it at the interaction boundary; a React render is not an authority update. */
export function createExactInteractionRefV2<T>(initial:T){
  let value=initial,version=0;
  return {
    get current(){return value;},
    set current(next:T){if(next!==value)version++;value=next;},
    get version(){return version;},
  };
}

export function useExactInteractionRefV2<T>(initial:T){
  const holder=useRef<ReturnType<typeof createExactInteractionRefV2<T>>>();
  return holder.current??=createExactInteractionRefV2(initial);
}

export type ExactPreviewAuthorityV2=Readonly<{selectionVersion:number;planeVersion:number}>;

export function sameExactPreviewAuthorityV2(a:ExactPreviewAuthorityV2,b:ExactPreviewAuthorityV2){
  return a.selectionVersion===b.selectionVersion&&a.planeVersion===b.planeVersion;
}

export function captureExactPreviewAuthorityV2(read:()=>ExactPreviewAuthorityV2){
  const started=read();
  return ()=>sameExactPreviewAuthorityV2(started,read());
}
