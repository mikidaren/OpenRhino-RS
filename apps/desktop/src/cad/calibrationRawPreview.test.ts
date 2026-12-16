import {expect,it} from "vitest";
import {LINES_PER_PAGE,scanRawLines,topCalibrationView,parseKnownPreviewLength} from "./calibrationRawPreview";
const source={id:"synthetic",sha256:"aa".repeat(32)};
const line=(x:number,y:number,u:number,v:number,z=0)=>[0,"LINE",8,"Plan",10,x,20,y,30,z,11,u,21,v,31,z];
const drawing=(entities:(string|number)[],units:(string|number)[]=[9,"$INSUNITS",70,0])=>
  [0,"SECTION",2,"HEADER",...units,0,"ENDSEC",0,"SECTION",2,"ENTITIES",...entities,0,"ENDSEC",0,"EOF",""].join("\n");
it("selects original record coordinates without filling missing fields",()=>{
  const lines=scanRawLines(drawing([...line(0,0,1000,0),0,"POINT",8,"Plan",10,99,
    0,"LINE",8,"Plan",10,0,20,0,30,0,11,1200,21,0,...line(6000,0,7000,0)]));
  expect(lines.map(l=>l.record)).toEqual([1,4]);
  const view=topCalibrationView({source,lines,name:"proof.dxf"},0)!;
  expect(view.pick(...view.project([6000,0,0]))).toEqual({ok:true,endpoint:{
    endpoint:0,entityPath:[4],position:[6000,0,0],source,space:"dxf-model-wcs-raw",
  }});
});
it("excludes paper, hidden, tilted, duplicate, invalid and partial records",()=>{
  const mixed=[...line(0,0,10,0),30,0,...line(0,0,20,0),67,1,...line(0,0,30,0),410,"Layout1",
    ...line(0,0,40,0),60,1,...line(0,0,50,0),210,1,220,0,230,0,
    0,"LINE",8,"Plan",10,0,20,0,30,0,11,"bad",21,0,31,0,...line(0,0,70,0)];
  expect(scanRawLines(drawing(mixed)).map(l=>l.record)).toEqual([7]);
});
it("refuses known or conflicting DXF declarations, non-explicit or non-positive operator lengths",()=>{
  expect(()=>scanRawLines(drawing(line(0,0,10,0),[9,"$INSUNITS",70,4]))).toThrow();
  expect(()=>scanRawLines(drawing(line(0,0,10,0),[9,"$INSUNITS",70,0,9,"$INSUNITS",70,0]))).toThrow();
  expect(scanRawLines(drawing(line(0,0,10,0),[]))).toHaveLength(1);
  expect(parseKnownPreviewLength("6000")).toBeNull();
  expect(parseKnownPreviewLength("0 mm")).toBeNull();
  expect(parseKnownPreviewLength("6000 毫米")).toEqual({value:6000,unit:"mm"});
});
it("treats overlap and nearby endpoints as ambiguous in Top, including endpoints on other pages",()=>{
  const lines=scanRawLines(drawing([...line(0,0,1000,0),...line(0,0,3000,0,25),...line(1001,0,4000,0)]));
  const view=topCalibrationView({source,lines,name:"proof.dxf"},0)!;
  for(const p of [[0,0,0],[1000,0,0]] as const) expect(view.pick(...view.project(p))).toEqual({ok:false,reason:"ambiguity"});
  const paged=Array.from({length:LINES_PER_PAGE+1},(_,i)=>({record:i+1,layer:"Plan",
    start:[(i%LINES_PER_PAGE)*20,0,0] as const,end:[(i%LINES_PER_PAGE)*20+10,0,0] as const}));
  const second=topCalibrationView({source,lines:paged,name:"paged.dxf"},1)!;
  expect(second.lines).toHaveLength(1);
  expect(second.pick(...second.project(paged[0]!.start))).toEqual({ok:false,reason:"ambiguity"});
});
