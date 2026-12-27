import {startRoundSolidV2} from "./roundExactPointCommandsV2";
import {singlePointV2,standalonePointV2} from "./standalonePointV2";
import {conicExactPointCommandsV2} from "./conicExactPointCommandsV2";
import {ellipseExactPointCommandV2} from "./ellipseExactPointCommandV2";
import {helixSpiralExactPointCommandsV2} from "./helixSpiralExactPointCommandsV2";
import {startPlane3PointV2,startPlaneV2,startPlaneVerticalV2,startSrfPtV2} from "./planeExactPointCommandsV2";
import type {ExactPointDefinitionV2} from "./exactPointCommandV2";
import {pathExactPointCommandsV2} from "./pathExactPointCommandsV2";
import {rectanglePolygonExactPointCommandsV2} from "./rectanglePolygonExactPointCommandsV2";
import {lineVariantExactPointCommandsV2} from "./lineVariantsExactPointCommandsV2";
import {analyticCurveExactPointCommandsV2} from "./analyticCurveExactPointCommandsV2";
import {solidExtraExactPointCommandsV2} from "./solidExtraExactPointCommandsV2";

const definitions:Readonly<Record<string,ExactPointDefinitionV2>>={
  Point:singlePointV2, Points:standalonePointV2,
  ...pathExactPointCommandsV2,
  ...lineVariantExactPointCommandsV2,
  ...analyticCurveExactPointCommandsV2,
  // The exact named curve remains available; a bare command uses the existing
  // native control-point workflow instead of requiring a weighted JSON-like draft.
  NurbsCurve:pathExactPointCommandsV2.Curve,
  ...conicExactPointCommandsV2,
  Ellipse:ellipseExactPointCommandV2,
  ...helixSpiralExactPointCommandsV2,
  Cylinder:{start:(raw,ctx)=>startRoundSolidV2("Cylinder",raw,ctx)},
  Cone:{start:(raw,ctx)=>startRoundSolidV2("Cone",raw,ctx)},
  Sphere:{start:(raw,ctx)=>startRoundSolidV2("Sphere",raw,ctx)},
  ...solidExtraExactPointCommandsV2,
  Plane:{start:startPlaneV2},
  Plane3Point:{start:startPlane3PointV2},
  PlaneVertical:{start:startPlaneVerticalV2},
  SrfPt:{start:startSrfPtV2},
  ...rectanglePolygonExactPointCommandsV2,
};

export function exactPointDefinitionV2(name:string){
  return Object.prototype.hasOwnProperty.call(definitions,name)?definitions[name]:undefined;
}

/** The prior certified named forms remain a separate non-interactive route. */
export function keepsExplicitExactCurveV2(name:string,raw:string){
  return ({
    Cylinder:/^(?:radius|height)\s*=/i,
    Cone:/^(?:radius|height)\s*=/i,
    Sphere:/^radius\s*=|^_?diameter$/i,
    Polyline:/^points\s*=/i,
    NurbsCurve:/\S/,
    Rectangle:/^(?:width|height|origin)\s*=/i,
    Circle:/^(?:radius|center)\s*=/i,
    Arc:/^(?:radius|start|end|center)\s*=/i,
  } as Readonly<Record<string,RegExp>>)[name]?.test(raw.trim())??false;
}
