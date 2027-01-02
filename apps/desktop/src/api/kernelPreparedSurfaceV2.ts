import {isProjectPullFeatureV2,matchesProjectionPreparationV2,type ProjectionLayerV2} from "./kernelProjectPullV2";
import {matchesOpenInterpPreparationV2,type ExactInterpolationOptionsV2} from "./kernelOpenInterpPreparedV2";

export type SurfacePreparationTargetV2=Readonly<{
  type:string;bodyId:string;authored?:boolean;closed?:boolean;mode?:string;degree?:number;
  batch?:ProjectionLayerV2;
  points?:readonly Readonly<{x:number;y:number;z:number}>[];
}> & ExactInterpolationOptionsV2;

function matchesPointCurve(feature:SurfacePreparationTargetV2, command:Record<string,unknown>):boolean {
  if(!feature.points||!Array.isArray(feature.points)||!feature.points.every(p=>p&&Number.isFinite(p.x)&&Number.isFinite(p.y)&&Number.isFinite(p.z)))return false;
  const {degree,knots,controls,closed}=command;
  if(command.type!=="nurbs_curve" || command.id!==feature.bodyId || closed!==feature.closed ||
      typeof closed!=="boolean" || typeof degree!=="number" || !Number.isSafeInteger(degree) ||
      degree<1 || degree>11 || !Array.isArray(controls) || !Array.isArray(knots) ||
      controls.length<=degree || controls.length>75 || knots.length!==controls.length+degree+1 ||
      !knots.every((k,i)=>Number.isFinite(k) && (i===0||k>=knots[i-1])) ||
      !controls.every(p=>Array.isArray(p)&&p.length===4&&p.every(Number.isFinite)&&p[3]===1) ||
      !feature.points || controls.length!==feature.points.length+(closed?degree:0)) return false;
  const points=feature.points,n=points.length;
  if(closed && (!knots.every((k,i)=>k===Math.min(Math.max(i-degree,0),n)) ||
      !controls[0].every((v:number,i:number)=>v===controls[controls.length-1][i]))) return false;
  if(feature.mode==="interpolate") return degree===Math.min(3,n-1);
  if(feature.mode!=="controls"||degree!==(feature.degree??Math.min(3,n-1))) return false;
  // Clamping blends the boundary poles; the untouched authored poles remain.
  const first=closed?degree-1:0,last=closed?n+1:n;
  return controls.slice(first,last).every((control,i)=>{
    const point=points[(first+i)%n];
    return control[0]===point.x && control[1]===point.y && control[2]===point.z;
  });
}

const ellipseKnots=[0,0,0,.25,.25,.5,.5,.75,.75,1,1,1];
function matchesEllipse(feature:SurfacePreparationTargetV2, command:Record<string,unknown>):boolean {
  const {degree,knots,controls,closed}=command;
  return command.type==="nurbs_curve"&&command.id===feature.bodyId&&degree===2&&closed===true&&
    Array.isArray(knots)&&knots.length===ellipseKnots.length&&knots.every((k,i)=>k===ellipseKnots[i])&&
    Array.isArray(controls)&&controls.length===9&&controls.every((p,i)=>Array.isArray(p)&&p.length===4&&
      p.every(Number.isFinite)&&(i%2?Math.abs(p[3]-Math.SQRT1_2)<=Number.EPSILON:p[3]===1));
}

function matchesSpiral(feature:SurfacePreparationTargetV2, command:Record<string,unknown>):boolean {
  const {degree,knots,controls,closed}=command;
  if(command.type!=="nurbs_curve"||command.id!==feature.bodyId||degree!==5||closed!==false||
      !Array.isArray(controls)||controls.length<6||controls.length>65536||(controls.length-1)%5!==0||
      !Array.isArray(knots)||knots.length!==controls.length+6)return false;
  return knots.every((k,i)=>Number.isFinite(k)&&(i===0||k>=knots[i-1]))&&
    controls.every(p=>Array.isArray(p)&&p.length===4&&p.every(Number.isFinite)&&p[3]===1);
}

/** A prepared response cannot redirect a creation to a different entity.
 * Capped extrusion is a strict B-rep archive; its body ID is inside that archive. */
export function matchesSurfacePreparationV2(feature:SurfacePreparationTargetV2,command:Record<string,unknown>|undefined):
  command is Record<string,unknown> {
  if(!feature||typeof feature!=="object"||Array.isArray(feature))return false;
  const fp=Object.getPrototypeOf(feature);
  if(fp!==Object.prototype&&fp!==null)return false;
  if(!command||typeof command!=="object"||Array.isArray(command))return false;
  const cp=Object.getPrototypeOf(command);
  if(cp!==Object.prototype&&cp!==null)return false;
  if(isProjectPullFeatureV2(feature.type))return matchesProjectionPreparationV2(feature.bodyId,feature.batch,command);
  if(feature.type==="curve_points")return matchesPointCurve(feature,command);
  if(feature.type==="open_interp_curve")return matchesOpenInterpPreparationV2(feature,command);
  if(feature.type==="ellipse")return matchesEllipse(feature,command);
  if(feature.type==="spiral_curve")return matchesSpiral(feature,command);
  if(feature.type==="offset_curve")
    return command.id===feature.bodyId && ["line","circle","arc"].includes(String(command.type));
  if(!["extrude_curve","planar_srf_curves","loft_curves"].includes(feature.type))
    return ["revolve","sweep1","sweep2"].includes(feature.type) && command.type===feature.type && command.id===feature.bodyId;
  if(feature.type==="extrude_curve"&&command.type==="extrude_centered_curve")return command.id===feature.bodyId;
  if(feature.authored){
    const expected=feature.type==="planar_srf_curves"?["planar_srf"]:feature.type==="loft_curves"?["loft_sections"]:
      ["extrude_profile","extrude_profile_options","sweep1"];
    return command.id===feature.bodyId&&expected.includes(String(command.type));
  }
  if(feature.type==="extrude_curve"&&command.type==="sweep1")return command.id===feature.bodyId;
  if(command.type!=="import_brep"||typeof command.archive!=="string")return false;
  try{
    const body=JSON.parse(command.archive);
    return body?.schema==="tomo.brep/2"&&body.id===feature.bodyId;
  }catch{return false;}
}
