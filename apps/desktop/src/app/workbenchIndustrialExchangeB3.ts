import type {MeasurementUnit} from "../core/measurement";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {IndustrialExportOptionsV2} from "./exactExchangeV2";
import {collectDrawingScope} from "./make2dWorkbenchB1";
const formats={"3dm":"3dm",step:"step",stp:"step",ifc:"ifc",ifc4:"ifc",skp:"skp",vff:"skp"} as const;
const nameFormat={ExportSTEP:"step",Export3DM:"3dm",ExportNative3DM:"3dm",ExportIFC:"ifc",ExportSKP:"skp",ExportSelected:"step"} as const;
export const isIndustrialExchange=(name:string)=>Object.prototype.hasOwnProperty.call(nameFormat,name);
export type IndustrialOptions=IndustrialExportOptionsV2&{selectedOnly:boolean};
export function parseIndustrialExchange(name:string,raw:string,unit:MeasurementUnit):IndustrialOptions|undefined{
  if(!isIndustrialExchange(name))return;
  let format=nameFormat[name as keyof typeof nameFormat] as IndustrialExportOptionsV2["format"],schema:"ap214"|"ap242"="ap242",version:7|8=8,selectedOnly=name==="ExportSelected",assembly:"geometry"|undefined;
  for(const token of raw.trim().replace(/\s*=\s*/g,"=").split(/\s+/).filter(Boolean)){
    const [k,v]=token.toLowerCase().split("="),value=(v??k).replace(/^\./,"");
    if((v===undefined||k==="format")&&value in formats){format=formats[value as keyof typeof formats];continue;}
    if(k==="assembly"&&value==="geometry"){assembly="geometry";continue;}
    if(k==="schema"&&(value==="ap214"||value==="ap242")){schema=value;continue;}
    if(k==="version"&&(value==="7"||value==="8")){version=Number(value) as 7|8;continue;}
    if(k==="selectedonly"&&/^(yes|true|1|no|false|0)$/.test(value)){selectedOnly=name==="ExportSelected"||/^(yes|true|1)$/.test(value);continue;}
    if(k==="unit"&&/^(mm|cm|m|ft|in)$/.test(value)){unit=value as MeasurementUnit;continue;}
    return;
  }
  if(assembly&&format!=="step")return;
  return {format,unit,selectedOnly,...(format==="3dm"?{version}:format==="step"?{schema,...(assembly?{assembly}:{})}:{})};
}
export function collectIndustrialExportScope(snapshot:ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>,view:KernelReadProjectionV2|undefined):string[]{
  return collectDrawingScope(snapshot,view,[])?.ids??[];
}

import type {ExactExchangeScope} from "./exactExchangeV2";
import type {AppLanguage} from "../i18n";
import type {CommandLog} from "./commands/dispatch/commandContracts";
export function routeIndustrialExportB3(parsed:{spec:{name:string};rawArgs:string},ports:{exactV2:ExactExchangeScope;exactPicks:ReturnType<typeof createExactInteractionSelectionV2>;view?:KernelReadProjectionV2;unit:MeasurementUnit;projectName:string;lang:AppLanguage;log:CommandLog},authorized?:()=>boolean):Promise<void>|undefined{
  const name=parsed.spec.name;if(!isIndustrialExchange(name)||!ports.exactV2.active())return;
  if(authorized?.()===false)return Promise.resolve();
  const parsedOptions=parseIndustrialExchange(name,parsed.rawArgs,ports.unit);
  if(!parsedOptions){ports.log("info",name+": choose Format=3DM/STEP/IFC/SKP, Schema=AP214/AP242, Assembly=Geometry (STEP geometry-only) or Version=7/8.");return Promise.resolve();}
  const {selectedOnly,...options}=parsedOptions;
  const label=(selectedOnly?"ExportSelected ":"Export ")+options.format.toUpperCase();
  const ids=selectedOnly?collectIndustrialExportScope(ports.exactPicks.get(),ports.view):undefined;
  if(ids&&!ids.length){ports.log("info",label+": select the native objects to export, then run again.");return Promise.resolve();}
  const lease=ports.exactV2.current(),owner=ports.exactV2.active();
  return import("./exactExchangeV2").then(async({exportExactExchangeV2})=>{
    const now=ports.exactV2.current();if(!lease||!owner||ports.exactV2.active()!==owner||now?.documentId!==lease.documentId||now.revision!==lease.revision||authorized?.()===false)return;
    const result=await exportExactExchangeV2(ports.exactV2,{...options,...(ids?{ids}:{})},ports.projectName,ports.lang);
    if(!result.ok){ports.log(result.code==="saveCancelled"?"info":"error",label+": "+result.message);return;}
    ports.log("result",label+": "+(result.delivery==="savedVerified"?"Saved and verified: ":"Download requested: ")+result.filename);
    if(result.assemblyProjection){const p=result.assemblyProjection;ports.log("info",`STEP geometry-only: exported ${p.exportedOccurrenceLeaves}/${p.occurrenceLeaves} occurrence leaves as independent world geometry from ${p.rootInstances} instances and ${p.linkedDefinitions} linked definitions; links are NOT preserved in STEP. The native document is unchanged; use 3DM for linked identity.`);}
    if(result.omitted?.length)ports.log("info",label+": "+result.omitted.length+" omitted — "+result.omitted.map(x=>x.entityId+": "+x.reason).join("; "));
  }).catch(e=>ports.log("error",label+": "+String(e)));
}
