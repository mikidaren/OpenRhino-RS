/** CPU fixture only; live Desktop uses the existing ordinary reader/convert path. */
import {cadDocumentToScene,parseDxfText,type CadImportOptions,type CadParsedDocument,type CadSceneImportResult} from "./tomoCad";
import {allocateCadIds} from "./allocateCadIds";
import {certifyPackedMixedDxf,type PackedMixedDxfReceipt} from "./packedMixedDxfReceipt";

/** Produce ordinary output once from the provided immutable decoded snapshot.
 * No license is issued unless literal opt-in and the raw + actual converted
 * scene agree. A rejected trial never rejects the normal DXF import result. */
export function prepareOrdinaryMixedDxf(
  fileName:string,decodedText:string,explicitFlag:unknown,options:CadImportOptions={},alreadyUsedIds:Iterable<string|undefined>=[],
):{parsed:CadParsedDocument;scene:CadSceneImportResult;receipt:PackedMixedDxfReceipt|null} {
  const parsed=parseDxfText(decodedText,explicitFlag==="1"),scene=allocateCadIds(cadDocumentToScene(parsed,options),alreadyUsedIds);
  return {parsed,scene,receipt:certifyPackedMixedDxf(fileName,parsed,scene,explicitFlag,options)};
}
