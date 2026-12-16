import {expect,it} from "vitest";
import {analyze} from "./paired-drawing-evidence/sheet-evidence-browser.mjs";
import {readPairedDrawing} from "./paired-drawing-evidence/read-paired-drawing.mjs";
import {projectPairedDrawingSheet} from "./projectPairedDrawingSheet";
import {firstSheetQuestion,loadSheetPreview} from "./drawingSheetReadout";

function sheet(headerCode, modelNote){
  let handle=0;
  const entity=(kind,layer,...data)=>[0,kind,5,(++handle).toString(16),8,layer,...data];
  const ring=(x)=>{
    const points=[[x,0],[x+6000,0],[x+6000,4000],[x,4000]];
    return points.flatMap(([a,b],i)=>{const [c,d]=points[(i+1)%4];return entity("LINE","OUTLINE",10,a,20,b,11,c,21,d);});
  };
  return [0,"SECTION",2,"HEADER",...(headerCode===null?[]:[9,"$INSUNITS",70,headerCode]),0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",...ring(0),...ring(8000),
    ...entity("TEXT","TITLE",1,"GROUND FLOOR PLAN | BUILDING A",10,2500,20,300,40,120),
    ...entity("TEXT","TITLE",1,"NORTH ELEVATION | BUILDING A",10,10500,20,300,40,120),
    ...entity("TEXT","MARK",1,"L01",10,3000,20,1000,40,120),
    ...(Array.isArray(modelNote)?modelNote:modelNote?[modelNote]:[]).flatMap((note,i)=>
      entity("TEXT","UNITS",1,"MODEL COORDINATE UNITS: "+note,10,2500,20,4900+i*200,40,120)),
    0,"ENDSEC",0,"EOF"].join("\n");
}
const read=text=>readPairedDrawing(new TextEncoder().encode(text).buffer,new AbortController().signal);

it.each([[4,"cm",["$INSUNITS","#12 · c"]],[null,["mm","cm"],["#12 · c","#13 · d"]]])(
  "reports only proven conflicting units and their original addresses (%s, %j)",async(headerCode,note,refs)=>{
    const text=sheet(headerCode,note);
    expect(analyze(text).units.reason).toBe("conflicting-model-scale-evidence");
    const raw=await read(text);
    expect(raw?.views.map(v=>v.kind)).toEqual(["plan","elevation"]);
    expect(raw.effects).toEqual({documentWrites:0,historyWrites:0,editableObjects:0,commands:[]});
    const projected=projectPairedDrawingSheet(raw);
    expect(projected.units.kind).toBe("conflict");
    expect(projected.units.witnesses.map(w=>w.ref)).toEqual(refs);
    expect(projected.units).not.toHaveProperty("value");
    expect(firstSheetQuestion(projected)).toBe("unit-conflict");
    const scope={};
    const lease=await loadSheetPreview({currentScope:()=>scope,read:async()=>projected});
    expect(lease.view()).toMatchObject({kind:"review",question:"unit-conflict",acknowledged:false});
    expect(lease.acknowledge()).toBe(false);
  });

it.each([[null,null,"no-independent-scale-witness"],[null,"cm","no-independent-scale-witness"],[99,null,"conflicting-or-unsupported-header"]])(
  "keeps absent, insufficient and unsupported units unverified (%s, %s)",async(headerCode,note,reason)=>{
    const text=sheet(headerCode,note);
    expect(analyze(text).units.reason).toBe(reason);
    const raw=await read(text);
    const projected=projectPairedDrawingSheet(raw);
    expect(firstSheetQuestion(projected)).toBe("units");
    expect(projected.units.kind).toBe("missing");
  });

it("preserves a supported scale when the original evidence agrees",async()=>{
  const projected=projectPairedDrawingSheet(await read(sheet(4,"mm")));
  expect(projected.units).toMatchObject({kind:"supported",value:{name:"mm",metresPerSourceUnit:.001}});
});
