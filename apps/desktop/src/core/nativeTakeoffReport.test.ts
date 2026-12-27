import {describe,expect,it} from "vitest";
import {formatNativeTakeoffReport} from "./nativeTakeoffReport";
import type {ExactQuantityReportV2} from "../app/exactQuantitiesV2";

const exact = (value:number)=>({method:"analytic_numeric" as const,value});
const missing = {method:"not_applicable" as const};
const fixture = {
  schema:"tomo.quantities/1",perimeterMeaning:"face_boundary_or_unique_body_topological_edges",documentId:"native-doc",revision:11,rootCount:2,leafCount:2,
  rows:[
    {id:"physical-body",rootId:"body-root",kind:"body",entityId:"wall-entity",partId:null,rootName:"Building",groups:[{id:"G1",name:"Building"}],locked:false,name:'墙,"北"\n层',objectId:"wall-id",instancePath:[],
      layer:{id:"L1",name:"楼层 1",path:["楼层 1"]},material:{id:"M1",name:"Concrete",owner:"wall-id",kind:"object"},definition:null,
      metrics:{areaM2:exact(6),volumeM3:exact(1.5),lengthM:missing,perimeterM:missing,centroidM:[1,2,3]}},
    {id:"curve-1",rootId:"block-1",kind:"curve",name:"=SUM(A1:A2)",objectId:"curve-id",instancePath:["block-1"],
      layer:null,material:null,definition:{id:"D1",name:"门窗"},metrics:{
        areaM2:missing,volumeM3:missing,lengthM:{method:"certified_interval",lower:1,upper:2},perimeterM:exact(0),centroidM:null}},
  ],
  groups:[{kind:"layer",id:"L1",name:"楼层 1",rootCount:1,leafCount:1,
    metrics:{areaM2:exact(6),volumeM3:exact(1.5),lengthM:missing,perimeterM:missing,centroidM:null}}],
  totals:{areaM2:exact(6),volumeM3:exact(1.5),lengthM:{method:"numeric_interval",lower:4,upper:5},perimeterM:exact(0),centroidM:null},
  coverage:{lengthM:{available:1,unavailable:0,notApplicable:1},volumeM3:{available:1,unavailable:0,notApplicable:1}},
  skipped:[{kind:"body",id:"hidden-reference",reason:"hidden"}],
} as unknown as ExactQuantityReportV2;

// Real RFC-4180 decoding, including escaped quotes, non-ASCII names and line breaks.
function parseCsv(s:string):string[][] {
  const records:string[][]=[];let row:string[]=[],field="",inQuotes=false;
  for(let i=1;i<s.length;i++){
    const c=s[i];
    if(c==='"'){if(inQuotes&&s[i+1]==='"'){field+='"';i++;}else inQuotes=!inQuotes;}
    else if(c===','&&!inQuotes){row.push(field);field="";}
    else if(c==='\r'&&s[i+1]==='\n'&&!inQuotes){row.push(field);records.push(row);row=[];field="";i++;}
    else field+=c;
  }
  return records;
}
describe("native quantity reports",()=>{
  it.each([["mm",1000],["cm",100],["m",1],["ft",1/0.3048],["in",1/0.0254]] as const)(
    "serializes actual native values and exact dimensions in %s",(unit,factor)=>{
      const json=JSON.parse(formatNativeTakeoffReport(fixture,unit,"json"));
      expect(json).toMatchObject({schema:"tomo.quantities.report/1",documentId:"native-doc",revision:11,rootCount:2,leafCount:2,
        units:{length:unit,area:unit+"²",volume:unit+"³"}});
      expect(json.rows[0].metrics.area.value).toBeCloseTo(6*factor**2,8);
      expect(json.rows[0].metrics.volume.value).toBeCloseTo(1.5*factor**3,8);
      expect(json.rows[0].metrics.centroid).toEqual([factor,2*factor,3*factor]);
      expect(json.rows[1].metrics.length).toEqual({method:"certified_interval",value:null,lower:factor,upper:factor*2});
      expect(json.rows[1].metrics.volume).toMatchObject({method:"not_applicable",value:null});
      expect(json.rows[1].metrics.perimeter.value).toBe(0);
      expect(json.rows[1].name).toBe("=SUM(A1:A2)");
      expect(json.groups[0].metrics.area.value).toBeCloseTo(6*factor**2,8);
      expect(json.totals.length).toEqual({method:"numeric_interval",value:null,lower:4*factor,upper:5*factor});
      expect(json.coverage.volumeM3).toEqual({available:1,unavailable:0,notApplicable:1});
      expect(json.skipped[0]).toMatchObject({id:"hidden-reference",reason:"hidden"});
    });
  it("decodes as UTF-8 Excel CSV with one BOM, dimensional headers and same-size rows",()=>{
    const csv=formatNativeTakeoffReport(fixture,"mm","csv");
    const bytes=new TextEncoder().encode(csv);
    expect(Array.from(bytes.slice(0,3))).toEqual([239,187,191]);
    expect(csv.slice(1)).not.toContain("\uFEFF");
    const [header,...rows]=parseCsv(new TextDecoder("utf-8",{ignoreBOM:true}).decode(bytes));
    expect(rows.every(row=>row.length===header!.length)).toBe(true);
    const get=(row:string[],column:string)=>row[header!.indexOf(column)];
    expect(get(rows[0]!,"Name")).toBe('墙,"北"\n层');
    expect(get(rows[0]!,"Native Entity ID")).toBe("wall-entity");
    expect(get(rows[0]!,"Root name")).toBe("Building");
    expect(JSON.parse(get(rows[0]!,"Group memberships")!)).toEqual([{id:"G1",name:"Building"}]);
    expect(get(rows[0]!,"Perimeter meaning")).toBe("face_boundary_or_unique_body_topological_edges");
    expect(get(rows[0]!,"Area (mm²)")).toBe("6000000");
    expect(get(rows[1]!,"Volume (mm³)")).toBe("");
    expect(get(rows[1]!,"Perimeter (mm)")).toBe("0");
    expect(get(rows[1]!,"Length lower (mm)")).toBe("1000");
    expect(get(rows[1]!,"Length upper (mm)")).toBe("2000");
    expect(get(rows[1]!,"Name")).toBe("'=SUM(A1:A2)");
    expect(get(rows[2]!,"Record")).toBe("layer");
    expect(get(rows[3]!,"Record")).toBe("total");
    expect(get(rows[3]!,"Length method")).toBe("numeric_interval");
    expect(JSON.parse(get(rows[3]!,"Coverage")!)).toMatchObject({volumeM3:{available:1,unavailable:0,notApplicable:1}});
    expect(get(rows[4]!,"Reason")).toBe("hidden");
  });
});
