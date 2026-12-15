import type { CurveData } from "../../types/blueprint";
import { toPt } from "./math";
import { makePencilSurface } from "./pencilSurface";

/** Keep the exact confirmed Circle samples as the disk's only frontier. */
export function makeCircleSurface(curve: CurveData) {
  if (curve.kind!=="Circle" || !curve.closed || curve.points.length<3 || curve.points.length>256) return null;
  const points=curve.points.map(toPt);
  const face=makePencilSurface([...points,points[0]!]);
  return face ? {...face,name:"Circle Face"} : null;
}
