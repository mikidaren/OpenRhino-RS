import {describe,it,expect} from "vitest";
import {attachmentReference,drawingProblem,initializeAttachment,type AgentAttachment} from "./nativeTomoAiAttachments";
import {renderToStaticMarkup} from "react-dom/server";
import {NativeTomoAIAttachmentCard} from "../components/NativeTomoAIAttachmentCard";

const pdf=(fields:Partial<AgentAttachment>={}):AgentAttachment=>({id:"pdf",name:"plans.pdf",kind:"pdf",state:"recognized",...fields});
const dwg=(fields:Partial<AgentAttachment>={}):AgentAttachment=>({id:"dwg",name:"plan.dwg",kind:"dwg",state:"recognized",...fields});
const grants={derivedText:true,publicResearch:false};
describe("native drawing attachment control (descriptor fixtures)",()=>{
  it("selects only actual sole PDF page, never invents page count or scale",()=>{
    expect(initializeAttachment(pdf({pageCount:1})).page).toBe(1);
    expect(initializeAttachment(pdf({pageCount:3})).page).toBeUndefined();
    expect(initializeAttachment(pdf({pageCount:null})).page).toBeUndefined();
    expect(drawingProblem([pdf({pageCount:3})],grants,"quick")).toBe("pageRequired");
    expect(drawingProblem([pdf({pageCount:3,page:4})],grants,"quick")).toBe("pageRequired");
    expect(drawingProblem([pdf({pageCount:3,page:2})],grants,"quick")).toBeUndefined();
    expect(attachmentReference(pdf({pageCount:3,page:2,scale:100,sha256:"not transmitted"}))).toEqual({id:"pdf",name:"plans.pdf",kind:"pdf",page:2,scale:100});
    expect(attachmentReference(pdf({pageCount:1,page:1}))).toEqual({id:"pdf",name:"plans.pdf",kind:"pdf",page:1});
    expect(drawingProblem([pdf({pageCount:1,page:1,scale:1.5})],grants,"quick")).toBe("scaleInvalid");
  });
  it("requires explicit intended unit for actual native Unitless DWG, preserves declared units",()=>{
    const unknown=dwg({sourceUnits:null});
    expect(drawingProblem([unknown],grants,"quick")).toBe("recognitionPending");
    const unitless=dwg({sourceUnits:"Unitless"});
    expect(drawingProblem([unitless],grants,"quick")).toBe("unitsRequired");
    expect(drawingProblem([{...unitless,units:"mm"}],grants,"quick")).toBeUndefined();
    expect(attachmentReference({...unitless,units:"mm"})).toEqual({id:"dwg",name:"plan.dwg",kind:"dwg",units:"mm"});
    const declared=dwg({sourceUnits:"Meters",units:"mm"});
    expect(attachmentReference(declared)).toEqual({id:"dwg",name:"plan.dwg",kind:"dwg"});
    expect(drawingProblem([declared],grants,"quick")).toBeUndefined();
  });
  it("never substitutes prompt, raw image or network permission for derived drawing grant",()=>{
    const actual=pdf({pageCount:1,page:1});
    expect(drawingProblem([actual],{derivedText:false,publicResearch:false},"quick")).toBe("derivedGrantRequired");
    expect(drawingProblem([actual],{derivedText:true,publicResearch:true},"quick")).toBe("localOnly");
    expect(drawingProblem([actual],grants,"professional")).toBe("quickOnly");
    expect(drawingProblem([actual,{id:"image",name:"image.png",kind:"image"}],grants,"quick")).toBe("singleDrawingOnly");
    expect(drawingProblem([pdf({state:"needs_local_recognition"})],grants,"quick")).toBe("recognitionPending");
  });
  it("renders only provided counts, not fabricated recognized geometry or guessed scale",()=>{
    const card=(attachment:AgentAttachment)=>renderToStaticMarkup(<NativeTomoAIAttachmentCard attachment={attachment} language="en" disabled={false} edit={()=>{}} remove={()=>{}}/>);
    expect(card(pdf({pageCount:3}))).toContain("Native page count");
    expect(card(pdf({pageCount:3}))).toContain("One selected page per run");
    expect(card(pdf({pageCount:3}))).not.toContain("Recognized model-space rows");
    expect(card(dwg({sourceUnits:"Millimeters",recognizedRows:7,unsupportedRows:2}))).toContain("Recognized model-space rows");
    expect(card(dwg({sourceUnits:"Millimeters"}))).not.toContain("Recognized model-space rows");
    expect(card(dwg({sourceUnits:"Unitless"}))).toContain("Choose units");
    expect(card(dwg({sourceUnits:"Meters"}))).not.toContain("Choose units");
  });
  it("uses the actual DXF units, distinguishes source omissions and only forwards explicit unitless choice",()=>{
    const dxf:AgentAttachment={id:"dxf",name:"review.dxf",kind:"dxf",state:"recognized",sourceUnits:"Millimeters",sourceInsunits:4,recognizedRows:6,omittedSourceRecords:2,omittedSessionSegments:1,excludedBlockRecords:3};
    expect(drawingProblem([dxf],grants,"quick")).toBeUndefined();
    expect(attachmentReference({...dxf,units:"cm"})).toEqual({id:"dxf",name:"review.dxf",kind:"dxf"});
    const unitless:AgentAttachment={...dxf,sourceUnits:"Unitless",sourceInsunits:undefined,recognizedRows:null,omittedSourceRecords:undefined,omittedSessionSegments:undefined,excludedBlockRecords:undefined};
    expect(drawingProblem([unitless],grants,"quick")).toBe("unitsRequired");
    expect(drawingProblem([{...unitless,units:"mm"}],{derivedText:false,publicResearch:false},"quick")).toBe("derivedGrantRequired");
    expect(attachmentReference({...unitless,units:"mm"})).toEqual({id:"dxf",name:"review.dxf",kind:"dxf",units:"mm"});
    expect(drawingProblem([{...unitless,units:"mm"}],grants,"quick")).toBeUndefined();
    const card=(attachment:AgentAttachment)=>renderToStaticMarkup(<NativeTomoAIAttachmentCard attachment={attachment} language="en" disabled={false} edit={()=>{}} remove={()=>{}}/>);
    expect(card(dxf)).toContain("Reviewed native curve fragments: 6");expect(card(dxf)).toContain("Omitted source records: 2");expect(card(dxf)).toContain("Omitted native segments: 1");expect(card(dxf)).toContain("Excluded block records: 3");expect(card(dxf)).not.toContain("Choose units");
    expect(card(unitless)).toContain("Choose units");expect(card(unitless)).not.toContain("Reviewed native curve fragments");
    expect(drawingProblem([{...dxf,state:"needs_local_recognition"}],grants,"quick")).toBe("recognitionPending");
  });
  it("permits unknown units only for explicitly authorized, host-supported DWG concept modeling",()=>{
    const unitless=dwg({sourceUnits:"Unitless"});
    const visual={...grants,images:true};
    expect(drawingProblem([unitless],visual,"quick",true)).toBeUndefined();
    expect(drawingProblem([unitless],visual,"quick",false)).toBe("dwgArchitectureUnavailable");
    expect(drawingProblem([unitless],{...visual,derivedText:false},"quick",true)).toBe("derivedGrantRequired");
    expect(drawingProblem([unitless],{...visual,publicResearch:true},"quick",true)).toBe("localOnly");
    expect(drawingProblem([unitless],visual,"professional",true)).toBe("quickOnly");
    expect(drawingProblem([unitless],visual,"professional",true,true)).toBeUndefined();
    expect(drawingProblem([unitless],{...visual,derivedText:false},"professional",true,true)).toBe("derivedGrantRequired");
    expect(drawingProblem([unitless],{...visual,publicResearch:true},"professional",true,true)).toBe("localOnly");
    expect(drawingProblem([{...unitless,units:"mm"}],grants,"professional",true,true)).toBe("quickOnly");
    expect(drawingProblem([pdf({pageCount:1,page:1})],visual,"professional",true,true)).toBe("quickOnly");
    expect(drawingProblem([{...unitless,kind:"dxf",units:"mm"}],visual,"professional",true,true)).toBe("quickOnly");
    expect(drawingProblem([unitless],grants,"quick",true)).toBe("unitsRequired");
    expect(drawingProblem([{...unitless,kind:"dxf"}],visual,"quick",true)).toBe("unitsRequired");
    expect(attachmentReference(unitless)).toEqual({id:"dwg",name:"plan.dwg",kind:"dwg"});
    const card=(enabled:boolean)=>renderToStaticMarkup(<NativeTomoAIAttachmentCard attachment={unitless} language="en" disabled={false} edit={()=>{}} remove={()=>{}} dwgArchitecture={{enabled,setEnabled:()=>{}}}/>);
    expect(card(false)).toContain("Build architectural concept from DWG");
    expect(card(false)).toContain("Choose units");
    expect(card(true)).toContain("Nominal drawing units (optional)");
    expect(card(true)).toContain("The original DWG stays local; no web search");
    expect(card(true)).toContain("not verified dimensions or an as-built survey");
    expect(card(true)).not.toContain("Intended drawing units");
  });
});
