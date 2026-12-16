type FaceVisibility = {
  visible?: boolean;
  colorWrite?: boolean;
  transparent?: boolean;
  opacity?: number;
  wireframe?: boolean;
};

/** A locked face blocks Rhino component picks only when its rendered
 * surface is actually opaque. Intentional see-through displays stay usable. */
export function lockedFaceOccludes(
  display: string, material: FaceVisibility | undefined, clipped: boolean,
) {
  if (clipped || display === "wireframe" || display === "ghosted" || display === "xray") return false;
  if (material?.visible === false || material?.colorWrite === false || material?.wireframe) return false;
  return !(material?.transparent && typeof material.opacity === "number" && Number.isFinite(material.opacity) && material.opacity < 1);
}
