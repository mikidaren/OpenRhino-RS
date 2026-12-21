export type SurfacePreparationTargetV2=Readonly<{type:string;bodyId:string}>;

/** A prepared response cannot redirect a creation to a different entity.
 * Capped extrusion is a strict B-rep archive; its body ID is inside that archive. */
export function matchesSurfacePreparationV2(feature:SurfacePreparationTargetV2,command:Record<string,unknown>|undefined):
  command is Record<string,unknown> {
  if(!command)return false;
  if(feature.type==="offset_curve")
    return command.id===feature.bodyId && ["line","circle","arc"].includes(String(command.type));
  if(feature.type!=="extrude_curve")
    return ["revolve","sweep1","sweep2"].includes(feature.type) && command.type===feature.type && command.id===feature.bodyId;
  if(command.type==="sweep1")return command.id===feature.bodyId;
  if(command.type!=="import_brep"||typeof command.archive!=="string")return false;
  try{
    const body=JSON.parse(command.archive);
    return body?.schema==="tomo.brep/2"&&body.id===feature.bodyId;
  }catch{return false;}
}
