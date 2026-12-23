import type { CurveData } from "../types/blueprint";
import type { MeshPlacementOptions } from "../core/geometry/meshPlacement";
import type { SessionStepOutcome } from "./interactive";
import { polarCurve } from "./polarCopies";
import { polarMatrix } from "./polarAxis";
import { mirrorCurve, rotateCurve, scaleCurve, translateCurve } from "./translateCurves";

type Action = NonNullable<SessionStepOutcome["transformAction"]>;
interface Plan {
  copy: boolean;
  affine: MeshPlacementOptions;
  edit: (curve: CurveData) => CurveData;
}

// Resolve defaults once so curves, meshes and cages use the same pivot and
// copy policy. Scene filtering, ID allocation, placement and Undo stay outside.
export function interactiveAffine(action: Action): Plan | null {
  const kind = action.kind;
  const copy = kind === "copy" || action.copy === true;
  const pivot: [number, number, number] = action.pivot ?? [0, 0, 0];
  switch (kind) {
    case "move":
    case "copy": {
      const translate: [number, number, number] = action.translate ?? [0, 0, 0];
      return { copy, affine: { translate }, edit: c => translateCurve(c, translate) };
    }
    case "rotate": {
      const degrees = action.rotateDegZ ?? 0;
      if (action.rotateAxis) {
        const scaleMatrix = polarMatrix(action.rotateAxis, degrees);
        return { copy, affine: { pivot, scaleMatrix }, edit: c => polarCurve(c, { pivot, scaleMatrix }) };
      }
      return { copy, affine: { pivot, rotateDeg: [0, 0, degrees] }, edit: c => rotateCurve(c, pivot, degrees) };
    }
    case "scale":
    case "scale2d": {
      const f = action.scaleFactor ?? 1;
      const xy = kind === "scale2d";
      return { copy, affine: { pivot, scale: [f, f, xy ? 1 : f] }, edit: c => scaleCurve(c, pivot, f, xy) };
    }
    case "mirror": {
      const origin = action.mirrorOrigin ?? pivot;
      const normal: [number, number, number] = action.mirrorNormal ?? [0, 0, 1];
      return { copy, affine: { pivot: origin, mirrorNormal: normal }, edit: c => mirrorCurve(c, origin, normal) };
    }
    case "scale1d":
    case "array_linear":
    case "array_rect":
    case "array_polar":
      return null; // specialized commit paths
    default: {
      const unsupported: never = kind;
      throw new Error("Unknown interactive transform: " + unsupported);
    }
  }
}
