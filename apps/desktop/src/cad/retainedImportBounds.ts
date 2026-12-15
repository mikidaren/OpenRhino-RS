import type { ImportBounds } from "./importArrival";

/** The read-only pack and its independently editable neighbors both enter
 * the drawing in the same transaction; fit their union, not one or the other. */
export function retainedImportBounds(a:ImportBounds|null,b:ImportBounds|null):ImportBounds|null {
  if (!a || !b) return a ?? b;
  return {
    min:[Math.min(a.min[0],b.min[0]),Math.min(a.min[1],b.min[1]),Math.min(a.min[2],b.min[2])],
    max:[Math.max(a.max[0],b.max[0]),Math.max(a.max[1],b.max[1]),Math.max(a.max[2],b.max[2])],
  };
}
