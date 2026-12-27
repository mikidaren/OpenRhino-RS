import {useEffect,type MutableRefObject} from "react";
import type {Viewport3DProps} from "../components/Viewport3D";
import type {KernelReadDisplay} from "./kernelReadDisplay";
import type {createQuadFrameGate} from "./quadFrameGate";

type Props=Pick<Viewport3DProps,"sceneVisibility"|"kernelRead"|"kernelViewportV2"|"displayMode"|"exactSelectionV2"|
  "exactMarqueeSelectionV2"|"exactSelectionIntentV2"|"exactSubObjectsV2">;
type Ports=Props & {
  kernelBinding:MutableRefObject<Props["kernelRead"]>;
  exactBinding:MutableRefObject<Props["kernelViewportV2"]>;
  kernelDisplayRef:MutableRefObject<KernelReadDisplay|null>;
  quadFrames:ReturnType<typeof createQuadFrameGate>;
};

/** Geometry synchronization and paint state use independent invalidation lanes. */
export function useKernelViewportPresentation({
  sceneVisibility,kernelRead,kernelViewportV2,displayMode,exactSelectionV2,exactMarqueeSelectionV2,
  exactSelectionIntentV2,exactSubObjectsV2,kernelBinding,exactBinding,kernelDisplayRef,quadFrames,
}:Ports) {
  useEffect(() => {
    kernelBinding.current=kernelRead;
    exactBinding.current=kernelViewportV2;
    const display=kernelDisplayRef.current;
    display?.sync(kernelRead?.view,kernelViewportV2?.view,sceneVisibility);
    if(display&&kernelViewportV2)kernelViewportV2.retainSelection?.(display,kernelViewportV2);
    quadFrames.invalidate();
  }, [sceneVisibility,kernelRead,kernelViewportV2,quadFrames]);
  useEffect(()=>{kernelDisplayRef.current?.setMode(displayMode);quadFrames.invalidate();},[displayMode,quadFrames]);
  useEffect(()=>{
    const display=kernelDisplayRef.current;
    display?.setNativeBatchGhost(kernelViewportV2?.view,kernelViewportV2?.nativePreview);
    quadFrames.invalidate();
    return ()=>{display?.setNativeBatchGhost();quadFrames.invalidate();};
  },[sceneVisibility,kernelRead?.view,kernelViewportV2?.view,kernelViewportV2?.nativePreview,quadFrames]);
  useEffect(()=>{
    const display=kernelDisplayRef.current;
    display?.setCornerPreview(kernelViewportV2?.view,kernelViewportV2?.curve?.preview);
    quadFrames.invalidate();
    return ()=>{display?.setCornerPreview();quadFrames.invalidate();};
  },[sceneVisibility,kernelRead?.view,kernelViewportV2?.view,kernelViewportV2?.curve?.preview,quadFrames]);
  useEffect(() => {
    kernelDisplayRef.current?.pointDisplay.highlight(exactMarqueeSelectionV2?.points??[]);
    kernelDisplayRef.current?.setExactSelectionV2(kernelViewportV2?.view,exactSelectionV2,exactMarqueeSelectionV2,exactSelectionIntentV2,exactSubObjectsV2);
    quadFrames.invalidate();
  // A changed legacy view also replaces the resident display objects.
  }, [sceneVisibility,kernelRead?.view,kernelViewportV2?.view,exactSelectionV2,exactMarqueeSelectionV2,exactSelectionIntentV2,exactSubObjectsV2,quadFrames]);
  useEffect(() => {
    kernelDisplayRef.current?.setExactCurveHighlightV2(kernelViewportV2?.view,kernelViewportV2?.curve?.readLease,
      kernelViewportV2?.curve?.selected,exactMarqueeSelectionV2?.curves);
    quadFrames.invalidate();
  }, [sceneVisibility,kernelRead?.view,kernelViewportV2?.view,kernelViewportV2?.curve,exactMarqueeSelectionV2,quadFrames]);
}
