import type {CurveData,TriMeshData} from "../types/blueprint";
import type {DraftingAnnotation} from "../viewport/drafting";

// Input is the formal scene, never viewport overlays. Layer identity is exact.
export function dxfLayerScope(layer:string, meshes:TriMeshData[], curves:CurveData[], annotations:DraftingAnnotation[]) {
  const belongs = (o:{layer?:string}) => (o.layer || "Default") === layer;
  const local = {
    meshes: meshes.filter(belongs).map(m=>m.layer ? m : {...m,layer}),
    curves: curves.filter(belongs).map(c=>c.layer ? c : {...c,layer}),
    // Imported labels may have explicit ownership. Do not infer layer for unattached text.
    annotations: annotations.filter(a => (a.kind==="text" || a.kind==="dot") &&
      "layer" in a && a.layer===layer),
  };
  return layer && (local.meshes.length || local.curves.length || local.annotations.length) ? local : null;
}
