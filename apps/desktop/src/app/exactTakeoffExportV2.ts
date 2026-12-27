import {formatNativeTakeoffReport,type NativeTakeoffFormat} from "../core/nativeTakeoffReport";
import {nativePickerV2,saveToPickedExportV2,type SaveReceiptV2} from "./saveExactExchangeV2";
import type {ExactQuantityReportV2} from "./exactQuantitiesV2";
import type {RhinoUnitSystem} from "../types/blueprint";
import type {AppLanguage} from "../i18n";

/** The report is a read-only snapshot with its native document/revision recorded.
 * Select Save from the panel to keep the user's click active for the native picker. */
export async function saveNativeTakeoffReport(
  report:ExactQuantityReportV2,units:RhinoUnitSystem,format:NativeTakeoffFormat,lang:AppLanguage,filename="quantity-takeoff",
):Promise<SaveReceiptV2>{
  const suffix="."+format;
  const name=filename.toLowerCase().endsWith(suffix)?filename:filename+suffix;
  const mime=format==="csv"?"text/csv":"application/json";
  const bytes=new TextEncoder().encode(formatNativeTakeoffReport(report,units,format));
  const choose=nativePickerV2(name,mime,lang);
  if(choose)return saveToPickedExportV2(choose,name,mime,bytes,()=>true);
  const url=URL.createObjectURL(new Blob([bytes],{type:mime+";charset=utf-8"}));
  const anchor=document.createElement("a");
  try{
    anchor.href=url;
    anchor.download=name;
    document.body.append(anchor);
    anchor.click();
    return {ok:true,filename:name,delivery:"downloadRequested"};
  }catch{
    return {ok:false,code:"downloadFailed",message:"The quantity report download could not be started."};
  }finally{
    anchor.remove();
    setTimeout(()=>URL.revokeObjectURL(url),1000);
  }
}
