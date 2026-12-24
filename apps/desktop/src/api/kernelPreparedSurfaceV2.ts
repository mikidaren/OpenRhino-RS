export type SurfacePreparationTargetV2=Readonly<{
  type:string;bodyId:string;authored?:boolean;closed?:boolean;mode?:string;degree?:number;
  points?:readonly Readonly<{x:number;y:number;z:number}>[];
}>;

function matchesPointCurve(feature:SurfacePreparationTargetV2, command:Record<string,unknown>):boolean {
  const {degree,knots,controls,closed}=command;
  if(command.type!=="nurbs_curve" || command.id!==feature.bodyId || closed!==feature.closed ||
      typeof closed!=="boolean" || typeof degree!=="number" || !Number.isSafeInteger(degree) ||
      degree<1 || degree>11 || !Array.isArray(controls) || !Array.isArray(knots) ||
      controls.length<=degree || controls.length>75 || knots.length!==controls.length+degree+1 ||
      !knots.every((k,i)=>Number.isFinite(k) && (i===0||k>=knots[i-1])) ||
      !controls.every(p=>Array.isArray(p)&&p.length===4&&p.every(Number.isFinite)&&p[3]===1) ||
      !feature.points || controls.length!==feature.points.length+(closed?degree:0)) return false;
  if(feature.mode==="interpolate") return degree===Math.min(3,feature.points.length-1);
  return feature.mode==="controls" && degree===(feature.degree??Math.min(3,feature.points.length-1)) &&
    controls.every((control,i)=>{
      const point=feature.points?.[i%feature.points.length];
      return point && control[0]===point.x && control[1]===point.y && control[2]===point.z;
    });
}

/** A prepared response cannot redirect a creation to a different entity.
 * Capped extrusion is a strict B-rep archive; its body ID is inside that archive. */
export function matchesSurfacePreparationV2(feature:SurfacePreparationTargetV2,command:Record<string,unknown>|undefined):
  command is Record<string,unknown> {
  if(!command)return false;
  if(feature.type==="curve_points")return matchesPointCurve(feature,command);
  if(feature.type==="offset_curve")
    return command.id===feature.bodyId && ["line","circle","arc"].includes(String(command.type));
  if(!["extrude_curve","planar_srf_curves","loft_curves"].includes(feature.type))
    return ["revolve","sweep1","sweep2"].includes(feature.type) && command.type===feature.type && command.id===feature.bodyId;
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
