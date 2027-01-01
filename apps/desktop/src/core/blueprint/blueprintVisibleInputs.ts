import type {NodeInstance,PinDef} from "../../types/blueprint";
import {roofCurveInputs} from "./roofCurveModes";

/** Keep saved legacy wires visible, without offering obsolete controls on
 * new nodes. The authored graph and the underlying native catalogue remain
 * unchanged; only the canvas's visible inputs and their anchors are filtered. */
export function blueprintVisibleInputs(inputs:readonly PinDef[],node:NodeInstance,connected?:ReadonlySet<string>):readonly PinDef[]{
  if(node.kind==="curve.fillet_corners"&&!connected?.has("samples"))
    return inputs.filter(pin=>pin.id!=="samples");
  return roofCurveInputs(inputs,node,connected);
}
