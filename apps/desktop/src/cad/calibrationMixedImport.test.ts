import { describe, expect, it } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { allocateCadIds } from "./allocateCadIds";
import { readCalibrationSource, type PreviewCalibrationRequest } from "./calibrationRawPreview";
import { calibrateCadByKnownLength } from "./calibrateCadByKnownLength";
import { decodeDxfImport } from "./decodeDxfImport";
import { createPendingCadCalibrationImport } from "./pendingCadCalibrationImport";
import { cadDocumentToScene, parseDxfText, type CadImportOptions } from "./tomoCad";
import mixedDxf from "./fixtures/calibration-line-arc-text.dxf?raw";
import unsupportedDxf from "./fixtures/calibration-line-xline.dxf?raw";

const allLayers = ["WITNESS", "CURVES", "NOTES"];
const expectedLabel = "门 A-01  6000 mm";

function load(source: string, fileName:string) {
  const bytes = new TextEncoder().encode(source);
  return { file:new File([bytes],fileName), doc:parseDxfText(decodeDxfImport(bytes)) };
}

async function traceEndpoints(file:File) {
  const { source, lines } = await readCalibrationSource(file,1);
  expect(lines).toHaveLength(1);
  const line = lines[0]!;
  const endpoint = (index:0|1): PreviewCalibrationRequest["endpoints"][number] => ({
    space:"dxf-model-wcs-raw", source, entityPath:[line.record], endpoint:index,
    position:index===0 ? line.start : line.end,
  });
  const draft: PreviewCalibrationRequest = {
    source,
    endpoints:[endpoint(0),endpoint(1)],
    known:{value:6,unit:"m",confirmedByUser:true,basis:"verified-specification",reference:"Synthetic 6 m span"},
    mode:{kind:"preserve-source-origin"},
  };
  const measurement = calibrateCadByKnownLength(draft);
  if (!measurement.ok) throw new Error(measurement.reason);
  return { line, draft, measurement };
}

describe("mixed model-space DXF uniform scale candidates", () => {
  it("uses one original LINE's two endpoints as evidence and scales every included ordinary entity", async () => {
    const {file,doc} = load(mixedDxf,"calibration-line-arc-text.dxf");
    const raw = await traceEndpoints(file);
    expect(raw.line).toEqual({record:2,layer:"WITNESS",start:[2000,1500,750],end:[8000,1500,750]});
    expect(raw.measurement.evidence).toMatchObject({rawLength:6000,knownMetres:6});
    expect(raw.measurement.metresPerRawUnit).toBe(0.001);
    expect(doc).toMatchObject({insunits:0,unitLabel:"Unitless",entityCount:3,entityBreakdown:{LINE:1,ARC:1,TEXT:1}});
    const options: CadImportOptions = {includeLayers:allLayers,centerToOrigin:false,
      unitScaleOverride:raw.measurement.metresPerRawUnit};
    // This is the ordinary import converter, not a claim that the current
    // LINE-only authorization binder already accepts a mixed drawing.
    const scaled = cadDocumentToScene(doc,options);
    expect(scaled.stats).toEqual({curves:2,meshes:0,annotations:1,layers:3,scaleApplied:0.001});
    expect(scaled.warnings).toEqual([]);
    expect(scaled.originOffset).toEqual([0,0,0]);
    expect(scaled.layers.map(layer=>layer.name).sort()).toEqual([...allLayers].sort());
    const [arc,line] = scaled.curves;
    expect(line).toMatchObject({kind:"Line",closed:false,layer:"WITNESS",
      points:[{x:2,y:1.5,z:.75},{x:8,y:1.5,z:.75}]});
    expect(line.points[1].x-line.points[0].x).toBe(6);

    // One editable Arc curve with continuous sampled CCW sweep through 0°;
    // no claim of analytic radius/sweep metadata retained in the project.
    expect(arc).toMatchObject({kind:"Arc",closed:false,layer:"CURVES"});
    expect(arc.points.length).toBeGreaterThan(16);
    const center = { x:3.2,y:-2.5,z:.75 };
    arc.points.forEach(({x,y,z},i)=>{
      const angle = (330+60*i/(arc.points.length-1))*Math.PI/180;
      expect(Math.hypot(x-center.x,y-center.y)).toBeCloseTo(1.2,12);
      expect(x).toBeCloseTo(center.x+1.2*Math.cos(angle),12);
      expect(y).toBeCloseTo(center.y+1.2*Math.sin(angle),12);
      expect(z).toBe(center.z);
    });
    const text = scaled.annotations[0];
    expect(text).toMatchObject({kind:"text",layer:"NOTES",value:expectedLabel,
      insertion:{x:9,y:-1.25,z:.75},height:.25,rotation:-12.5});
    expect(cadDocumentToScene(doc,{...options,includeLayers:["WITNESS"]}).stats).toMatchObject({curves:1,annotations:0});
    const ordinaryAtSourceScale = cadDocumentToScene(doc,{...options,unitScaleOverride:1});
    expect(ordinaryAtSourceScale.annotations[0]).toMatchObject({value:expectedLabel,height:250});
    expect(doc.insunits).toBe(0); // no new author-declared drawing units

    // Same ID-allocation and formal save boundaries as standard import.
    const persisted = allocateCadIds(scaled,scaled.curves.map(curve=>curve.id).concat(text.id));
    const layers = persisted.layers.map(({name,rgb})=>({name,color:rgb}));
    const reopened = deserializeTomo3DProject(serializeTomo3DProjectStrict({...persisted,layers,name:"Mixed calibrated fixture"}));
    if (!reopened.ok) throw new Error("The formal CAD fixture could not reopen");
    expect(reopened.project.curves).toEqual(persisted.curves);
    expect(reopened.project.annotations).toEqual(persisted.annotations);
    expect(reopened.project.layers).toEqual(layers);
  });

  it("the current LINE-only approval does not replace mixed ordinary import", () => {
    const {file,doc} = load(mixedDxf,"calibration-line-arc-text.dxf");
    expect(createPendingCadCalibrationImport(file,doc,()=>true)).toBeNull();
    expect(cadDocumentToScene(doc,{includeLayers:allLayers}).stats).toMatchObject({curves:2,annotations:1});
  });

  it("refuses a trailing raw XLINE even if the ordinary parser does not represent it", async () => {
    const {file,doc} = load(unsupportedDxf,"calibration-line-xline.dxf");
    expect(doc.entities.map(e=>e.kind)).toEqual(["LINE"]);
    expect((await traceEndpoints(file)).line.record).toBe(1);
    const control = load(unsupportedDxf.replace(/0\nXLINE\n[\s\S]*?(?=0\nENDSEC\n0\nEOF\n)/,""),
      "calibration-line-control.dxf");
    const controlPending = createPendingCadCalibrationImport(control.file,control.doc,()=>true);
    if (!controlPending) throw new Error("Removing the unsupported XLINE should leave an eligible LINE drawing.");
    const source = (await controlPending.preview()).source;
    const {draft} = await traceEndpoints(control.file);
    const options = {includeLayers:["WITNESS"],centerToOrigin:false};
    const verified = await controlPending.validate({
      ...draft,source,endpoints:[{...draft.endpoints[0],source},{...draft.endpoints[1],source}],
    },options);
    expect(verified.verify(cadDocumentToScene(control.doc,verified.options))).toBe(true);

    const pending = createPendingCadCalibrationImport(file,doc,()=>true);
    if (!pending) return; // synchronous refusal is also safe
    await expect(pending.preview()).rejects
      .toThrow(/Cannot prove original model-space LINE endpoints|CAD_CALIBRATION_SOURCE_MISMATCH/);
  });
});
