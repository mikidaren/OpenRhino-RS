import {standalonePointV2} from "./standalonePointV2";
import {conicExactPointCommandsV2} from "./conicExactPointCommandsV2";
import {startPlane3PointV2,startPlaneV2,startPlaneVerticalV2,startSrfPtV2} from "./planeExactPointCommandsV2";
import type {ExactPointDefinitionV2} from "./exactPointCommandV2";
import {pathExactPointCommandsV2} from "./pathExactPointCommandsV2";
import {rectanglePolygonExactPointCommandsV2} from "./rectanglePolygonExactPointCommandsV2";

const definitions:Readonly<Record<string,ExactPointDefinitionV2>>={
  Point:standalonePointV2, Points:standalonePointV2,
  ...pathExactPointCommandsV2,
  // The exact named curve remains available; a bare command uses the existing
  // native control-point workflow instead of requiring a weighted JSON-like draft.
  NurbsCurve:pathExactPointCommandsV2.Curve,
  ...conicExactPointCommandsV2,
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
    Polyline:/^points\s*=/i,
    NurbsCurve:/\S/,
    Rectangle:/^(?:width|height|origin)\s*=/i,
    Circle:/^(?:radius|center)\s*=/i,
    Arc:/^(?:radius|start|end|center)\s*=/i,
  } as Readonly<Record<string,RegExp>>)[name]?.test(raw.trim())??false;
}
