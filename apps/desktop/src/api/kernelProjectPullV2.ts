export const isProjectPullFeatureV2=(type:string):type is "project_curve"|"pull_curve"=>type==="project_curve"||type==="pull_curve";
export type ProjectionVectorV2=Readonly<{x:number;y:number;z:number}>;
export type ProjectionLayerV2=Readonly<{layer:string;objectIds:readonly string[]}>;
export type ExactProjectPullFeatureV2=Readonly<{
  bodyId:string;profile:string;target:Readonly<{body:string;face:string}>;batch?:ProjectionLayerV2;
}> & (Readonly<{type:"project_curve";direction:ProjectionVectorV2}>|Readonly<{type:"pull_curve"}>);

type Wire=Readonly<Record<string,unknown>>;
type CurveOutput=Wire & {type:"line"|"nurbs_curve";id:string};
const own=(obj: unknown, key: string): unknown =>
  (obj !== null && typeof obj === "object" && Object.prototype.hasOwnProperty.call(obj, key))
    ? (obj as Record<string, unknown>)[key] : undefined;
const record=(v:unknown):v is Wire=>!!v&&typeof v==="object"&&!Array.isArray(v)&&
  (Object.getPrototypeOf(v)===Object.prototype||Object.getPrototypeOf(v)===null);
export const isProjectedCurveV2=(v:unknown):v is CurveOutput=>record(v)&&
  (own(v,"type")==="line"||own(v,"type")==="nurbs_curve")&&typeof own(v,"id")==="string"&&(own(v,"id") as string).length>0;
export function preparedProjectionBatchV2(command:unknown){
  if(!record(command)||own(command,"type")!=="document_edit"||!record(own(command,"edit"))||
      own(own(command,"edit") as unknown, "kind")!=="create_on_layer_batch")return;
  const edit=own(own(command,"edit") as unknown, "edit");
  if(!record(edit)||typeof own(edit,"layer")!=="string"||!Array.isArray(own(edit,"objects"))||
      !(own(edit,"objects") as unknown[]).length)return;
  const objects: {object_id:string;geometry:CurveOutput}[]=[];
  for(const row of own(edit,"objects") as unknown[]){
    if(!record(row)||typeof own(row,"object_id")!=="string"||!isProjectedCurveV2(own(row,"geometry")))return;
    objects.push({object_id:own(row,"object_id") as string,geometry:own(row,"geometry") as CurveOutput});
  }
  if(new Set(objects.map(o=>o.geometry.id)).size!==objects.length||new Set(objects.map(o=>o.object_id)).size!==objects.length)return;
  return {layer:own(edit,"layer") as string,objects};
}
export function matchesProjectionPreparationV2(bodyId:string,batch:ProjectionLayerV2|undefined,command:Wire){
  if(!record(command))return false;
  if(!batch)return isProjectedCurveV2(command)&&own(command,"id")===bodyId;
  const actual=preparedProjectionBatchV2(command);
  return !!actual&&actual.layer===batch.layer&&actual.objects.length<=batch.objectIds.length&&
    actual.objects.every((o,i)=>
      o.object_id===batch.objectIds[i]&&o.geometry.id===bodyId+":"+(i+1));
}