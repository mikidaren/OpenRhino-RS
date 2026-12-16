import {createRequire} from "node:module";
import {expect,it,vi} from "vitest";
import {captureCadDrawingBatch,prepareDrawingExtrusion} from "../app/aiDrawingEvidence";
import {readOwnedMixedCadDxf} from "./mixedCadCalibrationSource";
const {drawing,textMarker}=createRequire(import.meta.url)("../../../../tools/cad-smoke/mixed-contour-app.cjs") as {
  drawing:(span?:number)=>Uint8Array;textMarker:string;
};

it.each([[6000,24],[6500,26]])("the real App runner fixture %s has the intended analytic rim and hole",async(span,baseArea)=>{
  const source=Uint8Array.from(drawing(span));
  const {proof,reason,doc}=await readOwnedMixedCadDxf(source.buffer);
  if(!proof) throw Error(reason);
  const staged=proof.stage({source:proof.source,endpoints:[proof.lineEndpoint(1,0)!,proof.lineEndpoint(1,1)!],
    mode:{kind:"preserve-source-origin"},
    known:{value:6000,unit:"mm",confirmedByUser:true,basis:"drawing-dimension",reference:"runner synthetic reference"}},
    ["WITNESS","PROFILE","NOTES"]);
  const evidence=staged.previewContours();
  if(evidence?.status!=="complete") throw Error("expected read-only contour evidence");
  const scope=evidence.scopes.find(s=>s.layer==="PROFILE");
  if(scope?.status!=="eligible") throw Error("expected closed PROFILE");
  expect(staged.result.stats).toMatchObject({curves:7,meshes:0,annotations:1,scaleApplied:.001});
  expect(staged.result.annotations[0]).toMatchObject({kind:"text",value:textMarker});
  expect(scope.candidates).toHaveLength(1);
  expect(scope.candidates[0]).toMatchObject({id:"contour-2",holes:[{orientation:"CW"}]});
  expect(scope.candidates[0]?.netAreaSquareMetres).toBeCloseTo(baseArea+1.75*Math.PI,10);
  expect(JSON.stringify(evidence)).not.toContain(textMarker);
  // Same evidence boundary used by App publishCadImport for mixed calibration:
  // only original options, not a preview capability or a measurement witness.
  const session={}, layerOptions={includeLayers:["WITNESS","PROFILE","NOTES"]};
  const batch=captureCadDrawingBatch(session,"synthetic-mixed-contour.dxf",doc,layerOptions,staged.result);
  expect(batch?.units).toBe("unverified");
  const write=vi.fn(()=>true);
  expect(prepareDrawingExtrusion("3000 mm",()=>({session,revision:4,batch,
    curveIds:[staged.result.curves[1]!.id!],sceneCurves:staged.result.curves,unavailable:new Set<string>()}),write))
    .toEqual({kind:"blocked",reason:"units"});
  expect(write).not.toHaveBeenCalled();
});
