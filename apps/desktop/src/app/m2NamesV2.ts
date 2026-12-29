import {isNativeSubdCommandV2} from "./exactSubdToolV2";
import {isBoundaryMoveV2} from "./wave5SurfaceInputV2";
const names=new Set([
  "EdgeSrf","MergeAllCoplanarFaces","FilletCorners","CloseCrv","Rebuild","Divide","WireCut",
  "BlendCrv","ArcBlend","Match","Connect","ChangeDegree","SimplifyCrv","ProjectToCPlane","Project","Pull",
  "TweenCurves","OffsetMultiple","Crv2View","DupEdge","DupBorder","Reverse","FitCrv","Fair","SubCrv","CurveBoolean",
  "NetworkSrf","Patch","BlendSrf","FilletSrf","Flip","Dir","UnrollSrf","CutPlane","PlaneThroughPt",
  "CrvSeam","MatchSrf","MergeSrf","Heightfield","SrfPtGrid","ExtrudeCrvTapered","ExtrudeCrvToPoint","ExtrudeCrvAlongCrv","CreateSolid","SetPt",
]);
const booleanNames=new Set(["BooleanUnion","BooleanDifference","BooleanIntersection","BooleanSplit"]);
export function isM2EditV2(name:string,raw:string){
  return isNativeSubdCommandV2(name,raw)||names.has(name)||isBoundaryMoveV2(name,raw)||(booleanNames.has(name)&&!raw.trim())||(name==="Sphere"&&/^_?diameter$/i.test(raw.trim()));
}
