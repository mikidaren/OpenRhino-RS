import { expect,it } from "vitest";
import type { DrawingReference, PairedDrawingReport,PairedSection } from "./paired-drawing-evidence/read-paired-drawing.mjs";
import { firstSheetQuestion } from "./drawingSheetReadout";
import { projectPairedDrawingSheet } from "./projectPairedDrawingSheet";

const ref=(ordinal:number):DrawingReference=>({ordinal,handle:ordinal.toString(16)});
const section:PairedSection={
  id:"section:A-A",kind:"section",space:"model",building:"A",status:"confirmed",
  titles:[{building:"A",source:ref(3)}],
  cuts:["A:L01:plan","A:L02:plan"].map((id,index)=>({id,centerline:ref(40+index),arrowheads:[ref(50+index)],endNames:[ref(60+index)]})),
  outline:[ref(10)],interior:[ref(30)],extentsM:[6,3.2],
  levels:[
    {id:"A:L01",elevationM:0,aboveBaseM:0,witnesses:[ref(21)]},
    {id:"A:L02",elevationM:3.2,aboveBaseM:3.2,witnesses:[ref(22)]},
  ],question:null,
};
const report:PairedDrawingReport={
  schema:"tomo-cad-wish-multiview-v1",units:{status:"confirmed",source:"header",unit:"mm",metresPerRawUnit:.001},
  unitProvenance:{kind:"dxf-header",tag:"$INSUNITS"},
  views:[{id:"A:L01:plan",kind:"plan",space:"model",title:ref(1),outline:[ref(11)],extentsM:[6,4]},
    {id:"A:L02:plan",kind:"plan",space:"model",title:ref(2),outline:[ref(12)],extentsM:[6,4]}],
  levels:[],ignoredPaper:[ref(99)],effects:{documentWrites:0,historyWrites:0,editableObjects:0,commands:[]},section,
};
it("projects two verified plan levels of the same section without silently choosing one",()=>{
  const projected=projectPairedDrawingSheet(report);
  expect(projected.pairing).toMatchObject({kind:"supported",value:{planIds:["A:L01:plan","A:L02:plan"],verticalId:section.id}});
  expect(projected.height).toMatchObject({kind:"supported",value:{baseMetres:0,topMetres:3.2}});
  expect(projected.units).toMatchObject({kind:"supported",witnesses:[{ref:"$INSUNITS"}]});
  expect(firstSheetQuestion(projected)).toBeNull();
  expect(JSON.stringify(projected)).not.toMatch(/ignoredPaper|editableObjects|commands|#99/);
});
it("questions a conflicting original section title without hiding separately recognized plans",()=>{
  const conflicted:PairedSection={...section,status:"review",building:null,levels:[],
    question:{code:"conflicting-qualified-section-title",scope:section.id,buildings:["A","B"],evidence:[ref(3),ref(4)]}};
  const projected=projectPairedDrawingSheet({...report,section:conflicted});
  expect(firstSheetQuestion(projected)).toBe("section-title-conflict");
  expect(projected.regions.filter(view=>view.confidence==="supported")).toHaveLength(2);
  expect(projected.regions.find(view=>view.id===section.id)?.confidence).toBe("conflict");
  expect(projected.pairing).toMatchObject({kind:"conflict",witnesses:[{ref:"#3 · 3"},{ref:"#4 · 4"}]});
  expect(projected.height).toEqual({kind:"missing"});
});
it("does not derive height from an unrelated additional storey or a missing cut",()=>{
  const additional={id:"A:L03",elevationM:8,aboveBaseM:8,witnesses:[ref(24)]};
  for(const changed of [{...section,levels:[...section.levels,additional]},
    {...section,cuts:section.cuts.slice(1)}]){
    const projected=projectPairedDrawingSheet({...report,section:changed});
    expect(projected.height).toEqual({kind:"missing"});
    expect(firstSheetQuestion(projected)).toBe("height");
  }
});
it("does not infer real-world units from size or ignored paper viewport evidence",()=>{
  const projected=projectPairedDrawingSheet({...report,unitProvenance:null});
  expect(firstSheetQuestion(projected)).toBe("units");
  expect(projected.units).toEqual({kind:"missing"});
});

it.each(["cross-view-datum-conflict","dimension-override-conflict"])(
  "preserves %s with the actual conflicting references, scoped to the paired plans", reason=>{
    const reviewed:PairedSection={...section,status:"review",levels:[],
      question:{code:"unverified-section-datums",scope:section.id,buildings:["A"],evidence:[ref(3)]}};
    const conflict={id:"A:L02",status:"review" as const,reason,elevationM:null,aboveBaseM:null,witnesses:[ref(26),ref(27)]};
    const project=(id:string)=>projectPairedDrawingSheet({...report,section:reviewed,levels:[{...conflict,id}]});
    const projected=project("A:L02");
    expect(firstSheetQuestion(projected)).toBe("height-conflict");
    expect(projected.height).toMatchObject({kind:"conflict",witnesses:[{ref:"#26 · 1a"},{ref:"#27 · 1b"}]});
    expect(firstSheetQuestion(project("B:L02"))).toBe("height");
  });

it("does not approve a contradictory relative height even when both levels are marked confirmed",()=>{
  const levels=[section.levels[0],{...section.levels[1],aboveBaseM:3.6}];
  const projected=projectPairedDrawingSheet({...report,section:{...section,levels}});
  expect(firstSheetQuestion(projected)).toBe("height-conflict");
  expect(projected.height.kind).toBe("conflict");
});

it("cannot treat an infinite relative height as confirmed",()=>{
  const levels=[section.levels[0],{...section.levels[1],aboveBaseM:Infinity}];
  const projected=projectPairedDrawingSheet({...report,section:{...section,levels}});
  expect(firstSheetQuestion(projected)).toBe("height");
  expect(projected.height.kind).toBe("missing");
});
