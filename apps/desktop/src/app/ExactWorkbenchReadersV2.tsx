import {lazy, useMemo, useSyncExternalStore} from "react";
import type {Viewport3DProps} from "../components/Viewport3D";
import type {ArchInspectorProps} from "../components/ArchInspector";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

const Viewport3D = lazy(() => import("../components/Viewport3D"));
const ArchInspector = lazy(() => import("../components/ArchInspector"));

type ExactSelectionSourceV2 = Pick<ReturnType<typeof createExactInteractionSelectionV2>, "get" | "subscribe">;

// Keep a committed selection's render work at the two consumers instead of
// synchronously rebuilding the entire workbench on each exact pointer-up.
export function ExactViewport3D({selectionSource,kernelViewportV2,...props}: Omit<Viewport3DProps,
  "exactSelectionV2" | "exactGumballSelectionV2" | "exactMarqueeSelectionV2"> & {selectionSource:ExactSelectionSourceV2}) {
  const snapshot=useSyncExternalStore(selectionSource.subscribe,selectionSource.get);
  const current=snapshot.view===kernelViewportV2?.view?snapshot:undefined;
  const selectedCurve=current?.curve;
  const gumball=useMemo(()=>{
    // Command operands still highlight, but idle transform handles must not capture the next pick.
    if(kernelViewportV2?.orderedPicking)return;
    const selection=resolveExactBatchSelectionV2(snapshot,kernelViewportV2);
    return selection?{snapshot,selection}:undefined;
  },[snapshot,kernelViewportV2]);
  const displayBinding=useMemo(()=>kernelViewportV2?.curve && selectedCurve
    ? {...kernelViewportV2,curve:{...kernelViewportV2.curve,selected:selectedCurve}} : kernelViewportV2,
    [kernelViewportV2,selectedCurve]);
  return <Viewport3D {...props} kernelViewportV2={displayBinding} exactSelectionV2={current?.body?.pick}
    exactSelectionIntentV2={current?.subObjects?.length?"subObject":current?.body?.intent} exactSubObjectsV2={current?.subObjects}
    exactSubPickV2={current?.body?.intent==="subObject"?current.body.pick:undefined} exactGumballSelectionV2={gumball} exactMarqueeSelectionV2={current?.group}/>;
}

export function ExactArchInspector({selectionSource,readView,...props}: Omit<ArchInspectorProps,"exactV2Selection"> &
    {selectionSource:ExactSelectionSourceV2;readView:KernelReadProjectionV2|undefined}) {
  const snapshot=useSyncExternalStore(selectionSource.subscribe,selectionSource.get);
  return <ArchInspector {...props} exactV2Selection={snapshot.view===readView?snapshot.body??null:null}/>;
}
