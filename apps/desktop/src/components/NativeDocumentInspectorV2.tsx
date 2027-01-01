import type { ComponentProps } from "react";
import { Native3dmGraphPanelV2 } from "./Native3dmGraphPanelV2";
import { NativeWallParametersPanelV2 } from "./NativeWallParametersPanelV2";

// Native relationships and parametric bindings belong in Properties, not Layer Manager.
export function NativeDocumentInspectorV2({ dockTab, ...props }: ComponentProps<typeof NativeWallParametersPanelV2> & { dockTab: string }) {
  if (dockTab !== "properties") return null;
  return <>
    <Native3dmGraphPanelV2 graph={props.nativeGraph} zh={props.zh}/>
    <NativeWallParametersPanelV2 {...props}/>
  </>;
}
