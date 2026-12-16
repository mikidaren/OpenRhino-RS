import { describe, expect, it } from "vitest";
import { createPendingCadCalibrationImport } from "./pendingCadCalibrationImport";
import { prepareMixedCadCalibrationSource, readOwnedMixedCadDxf } from "./mixedCadCalibrationSource";
import { parseDxfText } from "./tomoCad";
import type { PreviewCalibrationRequest } from "./calibrationRawPreview";
import fixture from "./fixtures/calibration-line-arc-text.dxf?raw";
import xline from "./fixtures/calibration-line-xline.dxf?raw";

const encode = (s:string) => new TextEncoder().encode(s);
const open = (text=fixture) => prepareMixedCadCalibrationSource(encode(text));
type Source = Awaited<ReturnType<typeof open>>;
const layers = ["WITNESS","CURVES","NOTES"];
const arc = (s:string) => s.replace(/(?<=0\nARC\n)[\s\S]*?(?=0\nLINE\n)/,section=>section.replace("10\n3200","10\n10000000000000000")
  .replace("20\n-2500","20\n10000000000000000").replace("40\n1200","40\n0.125"));
const inEntities = (s:string,record:string)=>s.replace("0\nENDSEC\n0\nEOF","0\n"+record+"\n0\nENDSEC\n0\nEOF");

function draftFor(prepared:Source): PreviewCalibrationRequest {
  const a=prepared.lineEndpoint(2,0), b=prepared.lineEndpoint(2,1);
  if (!a || !b) throw new Error("Fixture lost the two original LINE witnesses.");
  return {source:prepared.source,endpoints:[a,b],mode:{kind:"preserve-source-origin"},
    known:{basis:"verified-specification",confirmedByUser:true,reference:"Synthetic drawing",unit:"m",value:6}};
}

describe("unshipped mixed CAD calibration source verifier",()=>{
  it("binds the compatibility geometry to the raw record order and preserves the three kinds",async()=>{
    const prepared=await open();
    expect(prepared.records.map(({kind,ordinal,layer,handle})=>[kind,ordinal,layer,handle]))
      .toEqual([["ARC",1,"CURVES","19"],["LINE",2,"WITNESS","2A"],["TEXT",3,"NOTES","3B"]]);
    expect(prepared.source.sha256).toMatch(/^[a-f0-9]{64}$/);
    expect(prepared.lineEndpoint(1,0)).toBeNull();
    expect(prepared.lineEndpoint(3,0)).toBeNull();
    const {result, measurement,verify}=prepared.stage(draftFor(prepared),layers);
    expect(measurement.evidence).toMatchObject({rawLength:6000,knownMetres:6});
    expect(result.stats).toEqual({curves:2,meshes:0,annotations:1,layers:3,scaleApplied:.001});
    expect(result.curves[0]).toMatchObject({kind:"Arc",closed:false,layer:"CURVES"});
    expect(result.curves[0].points[16]).toMatchObject({x:4.4,z:.75});
    expect(result.curves[1]).toMatchObject({kind:"Line",points:[{x:2,y:1.5,z:.75},{x:8,y:1.5,z:.75}]});
    expect(result.annotations[0]).toMatchObject({kind:"text",value:"门 A-01  6000 mm",insertion:{x:9,y:-1.25,z:.75},
      height:.25,rotation:-12.5,layer:"NOTES"});
    expect(verify(result)).toBe(true);
    expect(prepared.stage(draftFor(prepared),["WITNESS","NOTES"]).result.stats)
      .toMatchObject({curves:1,annotations:1,layers:2});
    expect(createPendingCadCalibrationImport(new File([encode(fixture)],"fixture.dxf"),parseDxfText(fixture),()=>true)).toBeNull();
  });

  it("uses real CRLF input in the worker intake without normalizing its byte identity",async()=>{
    expect(fixture).not.toContain("\r"); // tracked synthetic canonical LF
    const lf=encode(fixture), crlf=encode(fixture.replace(/\n/g,"\r\n"));
    const openedLf=await readOwnedMixedCadDxf(lf.buffer);
    const openedCrlf=await readOwnedMixedCadDxf(crlf.buffer);
    if(!openedLf.proof||!openedCrlf.proof)throw Error("Both original byte streams must pass the production verifier.");
    const a=openedLf.proof,b=openedCrlf.proof;
    expect(openedCrlf.doc).toEqual(openedLf.doc);
    expect(b.records).toEqual(a.records);
    const rawHash=async(buffer:ArrayBuffer)=>Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",buffer)),
      byte=>byte.toString(16).padStart(2,"0")).join("");
    expect(a.source.sha256).toBe(await rawHash(lf.buffer));
    expect(b.source.sha256).toBe(await rawHash(crlf.buffer));
    expect(a.source.sha256).not.toBe(b.source.sha256);
    expect(b.stage(draftFor(b),layers).result).toEqual(a.stage(draftFor(a),layers).result);
    expect(()=>b.stage(draftFor(a),layers)).toThrow("CAD_MIXED_SCOPE");
  });

  it("withstands caller mutation and rejects witnesses from another session or changed bytes",async()=>{
    const bytes=encode(fixture);
    const pending=prepareMixedCadCalibrationSource(bytes);
    bytes.fill(0);
    const first=await pending, sameContent=await open();
    const changed=await open(inEntities(fixture,"TEXT\n5\n3C\n8\nNOTES\n10\n12000\n20\n240\n40\n100\n1\nMore notes"));
    expect(first.source.sha256).toBe(sameContent.source.sha256);
    expect(first.source.sha256).not.toBe(changed.source.sha256);
    expect(first.source.id).not.toBe(sameContent.source.id);
    expect(()=>first.stage(draftFor(sameContent),layers)).toThrow("CAD_MIXED_SCOPE");
    expect(()=>first.stage(draftFor(changed),layers)).toThrow("CAD_MIXED_SCOPE");
    const valid=draftFor(first), [a,b]=valid.endpoints;
    expect(()=>first.stage({...valid,endpoints:[{...a,position:[2000.001,1500,750]},b]},layers)).toThrow("CAD_MIXED_WITNESS");
    expect(()=>first.stage({...valid,endpoints:[{...a,entityPath:[1]},b]},layers)).toThrow("CAD_MIXED_WITNESS");
    expect(()=>first.stage({...valid,endpoints:[{...a,entityPath:[2,0]},b]},layers)).toThrow("CAD_MIXED_WITNESS");
    expect(()=>first.stage({...valid,endpoints:[{...a,source:{...first.source}},b]},layers)).toThrow("CAD_MIXED_WITNESS");
    expect(()=>first.stage(valid,["CURVES","NOTES"])).toThrow("CAD_MIXED_WITNESS");
    expect(Object.isFrozen(first.records)).toBe(true);
    expect(Object.isFrozen(a.position)).toBe(true);
  });

  it("rejects an auditor's red-team outputs with a lost entity, retagged Arc, or changed TEXT",async()=>{
    const prepared=await open();
    const {result,verify}=prepared.stage(draftFor(prepared),layers);
    const [arcCurve,line]=result.curves;
    const [text]=result.annotations;
    if (text.kind!=="text" || !line.id) throw Error("Expected one TEXT annotation and a distinct curve ID.");
    expect(verify({...result,curves:[line],stats:{...result.stats,curves:1}})).toBe(false);
    expect(verify({...result,curves:[{...arcCurve,kind:"Polyline"},line]})).toBe(false);
    expect(verify({...result,curves:[{...arcCurve,points:[...arcCurve.points].reverse()},line]})).toBe(false);
    expect(verify({...result,annotations:[],stats:{...result.stats,annotations:0}})).toBe(false);
    expect(verify({...result,annotations:[{...text,id:line.id}]})).toBe(false);
    expect(verify({...result,annotations:[{...text,value:"门 A-01 6000 mm"}]})).toBe(false);
    expect(verify({...result,annotations:[{...text,height:250}]})).toBe(false);
    const { id,kind,value,insertion,height }=text;
    expect(verify({...result,annotations:[{id,kind,value,insertion,height}]})).toBe(false);
    expect(verify({...result,annotations:[{...text,insertion:{...text.insertion,z:750}}]})).toBe(false);
    expect(verify({...result,layers:result.layers.slice(1),stats:{...result.stats,layers:2}})).toBe(false);
  });

  it.each(["XLINE","ATTDEF","INSERT"])("rejects source %s before any layer filter is possible",async(kind)=>{
    const text=kind==="XLINE" ? xline : xline.replace("0\nXLINE\n","0\n"+kind+"\n");
    await expect(open(text)).rejects.toThrow("CAD_MIXED_UNSUPPORTED_ENTITY_"+kind+" record 2");
  });

  it.each([
    ["duplicate source handle",fixture.replace("5\n3B","5\n2A"),"DUPLICATE_HANDLE"],
    ["duplicate coordinate field",fixture.replace("10\n2000","10\n2000\n10\n2001"),"DUPLICATE_FIELD_10"],
    ["invisible LINE",fixture.replace("5\n2A","5\n2A\n60\n1"),"UNSUPPORTED_GEOMETRY"],
    ["paper layer",fixture.replace("5\n3B","5\n3B\n410\nLayout1"),"PAPER_SPACE"],
    ["block definition",fixture.replace("0\nSECTION\n2\nENTITIES","0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nB1\n0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES"),"UNSUPPORTED_BLOCK_DEFINITION"],
    ["layer alias normalized by ordinary importer",fixture.replace("5\n19\n8\nCURVES","5\n19\n8\ncurves"),"PARSED_MISMATCH"],
    ["partial text formatting",fixture.replace("A-01  6000 mm","A-01  6000 %%d"),"TEXT"],
    ["unsupported TEXT alignment",fixture.replace("5\n3B","5\n3B\n72\n2"),"TEXT"],
    ["invalid declared ARC sweep",fixture.replace("51\n30","51\n330"),"ARC"],
    ["known drawing units outside pilot",fixture.replace("$INSUNITS\n70\n0","$INSUNITS\n70\n4"),"PARSED_MISMATCH"],
  ])("rejects %s rather than silently converting",async(_label,text,reason)=>{
    await expect(open(text)).rejects.toThrow("CAD_MIXED_"+reason);
  });

  it("rejects an Arc whose sample points collapse at the document's numeric scale",async()=>{
    const prepared=await open(arc(fixture));
    expect(()=>prepared.stage(draftFor(prepared),layers)).toThrow("CAD_MIXED_CONVERSION_MISMATCH");
  });
});
