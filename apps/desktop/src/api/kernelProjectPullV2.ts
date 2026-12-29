export const isProjectPullFeatureV2=(type:string):type is "project_curve"|"pull_curve"=>type==="project_curve"||type==="pull_curve";
export type ProjectionVectorV2=Readonly<{x:number;y:number;z:number}>;
export type ProjectionLayerV2=Readonly<{layer:string;objectIds:readonly string[]}>;
export type ExactProjectPullFeatureV2=Readonly<{
  bodyId:string;profile:string;target:Readonly<{body:string;face:string}>;batch?:ProjectionLayerV2;
}> & (Readonly<{type:"project_curve";direction:ProjectionVectorV2}>|Readonly<{type:"pull_curve"}>);

type Wire=Readonly<Record<string,unknown>>;
type CurveOutput=Wire & {type:"line"|"nurbs_curve";id:string};
const record=(v:unknown):v is Wire=>!!v&&typeof v==="object"&&!Array.isArray(v);
export const isProjectedCurveV2=(v:unknown):v is CurveOutput=>record(v)&&
  (v.type==="line"||v.type==="nurbs_curve")&&typeof v.id==="string"&&v.id.length>0;
export function preparedProjectionBatchV2(command:unknown){
  if(!record(command)||command.type!=="document_edit"||!record(command.edit)||command.edit.kind!=="create_on_layer_batch")return;
  const edit=command.edit.edit;
  if(!record(edit)||typeof edit.layer!=="string"||!Array.isArray(edit.objects)||!edit.objects.length)return;
  const objects: {object_id:string;geometry:CurveOutput}[]=[];
  for(const row of edit.objects){
    if(!record(row)||typeof row.object_id!=="string"||!isProjectedCurveV2(row.geometry))return;
    objects.push({object_id:row.object_id,geometry:row.geometry});
  }
  if(new Set(objects.map(o=>o.geometry.id)).size!==objects.length||new Set(objects.map(o=>o.object_id)).size!==objects.length)return;
  return {layer:edit.layer,objects};
}
export function matchesProjectionPreparationV2(bodyId:string,batch:ProjectionLayerV2|undefined,command:Wire){
  if(!batch)return isProjectedCurveV2(command)&&command.id===bodyId;
  const actual=preparedProjectionBatchV2(command);
  return actual?.layer===batch.layer&&actual.objects.every((o,i)=>
    o.object_id===batch.objectIds[i]&&o.geometry.id===bodyId+":"+(i+1));
}
