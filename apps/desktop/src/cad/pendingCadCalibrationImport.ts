import {calibrateCadByKnownLength} from "./calibrateCadByKnownLength";
import {readCalibrationSource,type PreviewCalibrationRequest,type PreviewSource} from "./calibrationRawPreview";
import type {CadImportOptions,CadParsedDocument,CadSceneImportResult} from "./tomoCad";

export type CalibrationImportConfirmation=Readonly<{request:PreviewCalibrationRequest; current:()=>boolean}>;
export type PendingCadCalibrationImport=NonNullable<ReturnType<typeof createPendingCadCalibrationImport>>;
const equalPoint=(a:readonly number[]|undefined,b:readonly number[])=>a?.length===3 && a.every((n,i)=>n===b[i]);

/** This first import path excludes unoriented/unsupported/mixed entity sets; the
 * existing manual scale path remains independent. The exact File and project
 * lease belong to the caller, not to a user-editable import options field. */
export function createPendingCadCalibrationImport(file:File,doc:CadParsedDocument,current:()=>boolean){
  if(!/\.dxf$/i.test(file.name) || doc.insunits!==0 || doc.unitLabel!=="Unitless" ||
    doc.invalidUnitDeclaration || doc.skippedPaperSpace || doc.blocksCount || !doc.entities.length ||
    doc.entities.some(e=>e.kind!=="LINE")) return null;
  const validLayers=new Set(doc.layers.filter(l=>l.visible && !l.frozen && !l.locked).map(l=>l.name));
  if(doc.entities.some(e=>!validLayers.has(e.layer))) return null;
  let cached:Promise<PreviewSource>|undefined;
  async function preview(){
    if(!current()) throw Error("CAD_CALIBRATION_EXPIRED");
    const src=await (cached??=readCalibrationSource(file,1,true).then(raw=>{
      if(raw.lines.length!==doc.entities.length || raw.lines.some((line,i)=>{
        const entity=doc.entities[i]!;
        return line.layer!==entity.layer || !equalPoint(entity.start,line.start) || !equalPoint(entity.end,line.end);
      })) throw Error("CAD_CALIBRATION_SOURCE_MISMATCH");
      return raw;
    }));
    if(!current()) throw Error("CAD_CALIBRATION_EXPIRED");
    return src;
  }
  async function validate(request:PreviewCalibrationRequest, options:CadImportOptions){
    if(options.centerToOrigin || options.unitScaleOverride!==undefined || !options.includeLayers?.length)
      throw Error("CAD_CALIBRATION_OPTIONS");
    const chosenLayers=new Set(options.includeLayers);
    if([...chosenLayers].some(layer=>!validLayers.has(layer))) throw Error("CAD_CALIBRATION_LAYERS");
    const src=await preview();
    if(!current() || request.source!==src.source || request.mode.kind!=="preserve-source-origin")
      throw Error("CAD_CALIBRATION_EXPIRED");
    for(const p of request.endpoints){
      const line=p.entityPath.length===1 && src.lines.find(line=>line.record===p.entityPath[0]);
      if(!line || p.source!==src.source || !chosenLayers.has(line.layer) || (p.endpoint!==0 && p.endpoint!==1) ||
        !equalPoint(p.position,p.endpoint===0 ? line.start : line.end)) throw Error("CAD_CALIBRATION_WITNESS");
    }
    if(request.endpoints[0].position[2]!==request.endpoints[1].position[2]) throw Error("CAD_CALIBRATION_ELEVATION");
    const staged=calibrateCadByKnownLength(request);
    if(!staged.ok) throw Error("CAD_CALIBRATION_LENGTH");
    const scale=staged.metresPerRawUnit;
    const usedLines=src.lines.filter(line=>chosenLayers.has(line.layer));
    return {
      options:{...options,includeLayers:[...chosenLayers],centerToOrigin:false,unitScaleOverride:scale},
      measure:{rawLength:staged.evidence.rawLength,knownMetres:staged.evidence.knownMetres,metresPerRawUnit:scale},
      verify(result:CadSceneImportResult){
        if(!current() || result.stats.scaleApplied!==scale ||
          !equalPoint(result.originOffset,[0,0,0]) ||
          result.meshes.length || result.annotations.length || result.curves.length!==usedLines.length) return false;
        return usedLines.every((line,i)=>{
          const c=result.curves[i]!;
          if(c.closed || c.kind!=="Line" || c.layer!==line.layer || c.points.length!==2) return false;
          const [a,b]=c.points.map(p=>[p.x,p.y,p.z]) as [number[],number[]];
          if(!a.every(Number.isFinite) || !b.every(Number.isFinite) ||
            !equalPoint(a,line.start.map(n=>n*scale)) || !equalPoint(b,line.end.map(n=>n*scale))) return false;
          const raw=Math.hypot(...line.end.map((n,j)=>n-line.start[j]!));
          const actual=Math.hypot(...b.map((n,j)=>n-a[j]!));
          return Number.isFinite(actual) && actual>0 && Math.abs(actual/(raw*scale)-1)<=1e-6;
        });
      },
    };
  }
  return {preview,validate,current};
}
