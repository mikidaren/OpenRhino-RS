/** Private CPU/Host seam only. Not imported by App or the ordinary DXF reader. */
import type {CadImportOptions,CadParsedDocument,CadSceneImportResult} from "./tomoCad";
import type {MixedCadCanonicalInput} from "../viewport/packedCadMixedTransfer";

const receipts=new WeakSet<PackedMixedDxfReceipt>();
export interface PackedMixedDxfReceipt {
  readonly filename:string;
  readonly curves:CadSceneImportResult["curves"];
  readonly annotations:CadSceneImportResult["annotations"];
  readonly scope:MixedCadCanonicalInput["source"];
}
export function isPackedMixedDxfReceipt(receipt:PackedMixedDxfReceipt):boolean{return receipts.has(receipt);}

/** After the ordinary editable conversion. The inventory came from its own
 * single tokenizer (inline or the same trusted reader Worker response). */
export function certifyPackedMixedDxf(
  fileName:string,parsed:CadParsedDocument,scene:CadSceneImportResult,explicitFlag:unknown,options:CadImportOptions={},
):PackedMixedDxfReceipt|null {
  const reject=null;
  if(explicitFlag!=="1"||!/\.dxf$/i.test(fileName)||!!options.centerToOrigin||
      options.unitScaleOverride!==undefined||(options.curveSegments!==undefined&&options.curveSegments!==32)||
      parsed.invalidUnitDeclaration||!parsed.insunits||parsed.skippedPaperSpace||parsed.skippedMInsert||
      parsed.blocksCount||scene.meshes.length||scene.skippedMInsert||scene.curves.length<512||
      parsed.unitLabel==="Unitless"||!Number.isFinite(scene.stats.scaleApplied)||scene.stats.scaleApplied<=0||
      scene.originOffset.some(v=>v!==0)||
      parsed.layers.some(layer=>!layer.visible||layer.frozen||layer.locked))return reject;
  try{
    const counts=parsed.mixedSnapInventory;
    if(!counts||parsed.entities.length!==counts.LINE+counts.ARC+counts.TEXT||
      Object.entries(counts).some(([kind,value])=>(parsed.entityBreakdown[kind]??0)!==value)||
      scene.curves.length!==counts.LINE+counts.ARC||scene.annotations.length!==counts.TEXT||
      scene.annotations.some(annotation=>annotation.kind!=="text"))return reject;
    let curveIx=0,annotationIx=0;
    for(const entity of parsed.entities){
      if(entity.kind==="TEXT"){
        const annotation=scene.annotations[annotationIx++];
        if(!annotation?.id||annotation.kind!=="text"||!("layer" in annotation)||annotation.layer!==entity.layer||annotation.value!==(entity.text??""))return reject;
      }else{
        const c=scene.curves[curveIx++];
        if(!c?.id||c.layer!==entity.layer||c.closed||
          !(entity.kind==="LINE"?c.kind==="Line"&&c.points.length===2:c.kind==="Arc"&&c.points.length>2))return reject;
      }
    }
    const scope=Object.freeze({format:"editable-dxf" as const,counts:Object.freeze({...counts}),meshCount:0,
      lockedCount:0,retainedCount:0,annotationKinds:Object.freeze(scene.annotations.map(a=>a.kind))});
    const receipt=Object.freeze({filename:fileName,curves:scene.curves,annotations:scene.annotations,scope});
    receipts.add(receipt);
    return receipt;
  }catch{return reject;}
}
