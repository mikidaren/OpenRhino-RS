import {mountExactUnionReplacementV2,type ExactUnionReplacementV2} from "./exactUnionReplacementSceneV2";
import {useEffect,type RefObject} from "react";
import type {Scene} from "three";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import type {GripOverlayV2} from "./exactSubGripDragV2";
import type {KernelReadDisplay} from "./kernelReadDisplay";
import {mountExactGripPreview} from "./exactGripPreviewSceneV2";
import {mountExactOutputsPreviewV2,type ExactOutputPresentationV2} from "./exactOutputsPreviewSceneV2";

/** Keep native previews separate from the authority and committed draw objects. */
export function useExactPreviewPresentationV2(scene:RefObject<Scene>,display:RefObject<KernelReadDisplay>,
    view:KernelReadProjectionV2|undefined,grip:GripOverlayV2|undefined,outputs:ExactOutputPresentationV2|undefined,
    frames:{invalidate():void},union?:ExactUnionReplacementV2){
  useEffect(()=>mountExactUnionReplacementV2(scene.current,display.current,view,union,()=>frames.invalidate()),[scene,display,view,union,frames]);
  useEffect(()=>mountExactGripPreview(scene.current,display.current,view,grip,()=>frames.invalidate()),
    [scene,display,view,grip,frames]);
  useEffect(()=>mountExactOutputsPreviewV2(scene.current,view,outputs,()=>frames.invalidate()),
    [scene,view,outputs,frames]);
}
