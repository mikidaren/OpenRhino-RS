import {describe,expect,it} from "vitest";
import {decodeExactMeasurementV2,exactAngleInputV2,prepareExactMeasurementV2} from "./exactMeasurementV2";

const lease={documentId:"measure",revision:7};
const body={kind:"body",entityId:"box",metric:"volume"} as const;
const vec=(x:number,y:number,z:number)=>({x,y,z});
const physical={area:52,volume:24,centroid:vec(1,1.5,2),bounds_min:vec(0,0,0),bounds_max:vec(2,3,4)};
function reply(output:unknown, revision=lease.revision, bodyRevision=revision, doc=lease.documentId) {
  return {ok:true,protocolVersion:2,documentId:doc,revision,result:{op:"execute",
    reply:{base_revision:lease.revision,revision:bodyRevision,output}}};
}
describe("exact measurement v2 read contract",()=>{
  it("requests analytic mass properties for one explicit body and decodes SI values",()=>{
    const q=prepareExactMeasurementV2(lease,body)!;
    expect(JSON.parse(q.request)).toEqual({protocolVersion:2,documentId:"measure",op:"execute",expectedRevision:7,
      command:{type:"mass_properties",entity:"box"}});
    expect(decodeExactMeasurementV2(q,reply({kind:"mass_properties",value:physical}),lease)).toEqual({
      kind:"body",metric:"volume",value:{areaM2:52,volumeM3:24,centroidM:vec(1,1.5,2),boundsMinM:vec(0,0,0),boundsMaxM:vec(2,3,4)}});
  });
  it("retires stale, unexpected mutation, wrong owner and wrong reply kind",()=>{
    const q=prepareExactMeasurementV2(lease,body)!;
    const observed=reply({kind:"mass_properties",value:physical});
    expect(decodeExactMeasurementV2(q,observed,{...lease,revision:8})).toBeUndefined();
    expect(decodeExactMeasurementV2(q,reply({kind:"mass_properties",value:physical},7,8),lease)).toBeUndefined();
    expect(decodeExactMeasurementV2(q,reply({kind:"mass_properties",value:physical},7,7,"old"),lease)).toBeUndefined();
    expect(decodeExactMeasurementV2(q,reply({kind:"edited"}),lease)).toBeUndefined();
  });
  it("never turns rejected/open body or malformed numeric properties into a result",()=>{
    const q=prepareExactMeasurementV2(lease,body)!;
    expect(decodeExactMeasurementV2(q,{ok:false,error:{code:"geometryRejected"},revision:7},lease)).toBeUndefined();
    for(const value of [{...physical,volume:0},{...physical,area:Infinity},{...physical,bounds_max:vec(-2,3,4)},
      {...physical,centroid:vec(9,0,0)},{...physical,bounds_min:[0,0,0]}])
      expect(decodeExactMeasurementV2(q,reply({kind:"mass_properties",value}),lease)).toBeUndefined();
  });
  it("wraps exact point Distance and refuses malformed targets",()=>{
    const q=prepareExactMeasurementV2(lease,{kind:"distance",start:vec(0,0,0),end:vec(3,4,12)})!;
    expect(JSON.parse(q.request).command).toEqual({type:"distance",start:vec(0,0,0),end:vec(3,4,12)});
    expect(decodeExactMeasurementV2(q,reply({kind:"distance",metres:13}),lease)).toEqual({kind:"distance",metres:13});
    expect(decodeExactMeasurementV2(q,reply({kind:"distance",metres:-1}),lease)).toBeUndefined();
    expect(prepareExactMeasurementV2(lease,{kind:"distance",start:vec(Infinity,0,0),end:vec(1,0,0)})).toBeUndefined();
    expect(prepareExactMeasurementV2(lease,{...body,entityId:"bad\u0000name"})).toBeUndefined();
  });
});

describe("native curve length and four-point angle are read-only wire operations",()=>{
  const wire=(op:string, fields:object)=>({ok:true,protocolVersion:2,documentId:"measure",revision:7,result:{op,...fields}});
  it("pins the curve ID and rejects wrong, stale, and invalid length receipts",()=>{
    const q=prepareExactMeasurementV2(lease,{kind:"length",entityId:"picked"})!;
    expect(JSON.parse(q.request)).toEqual({protocolVersion:2,documentId:"measure",expectedRevision:7,op:"measure_curve_length",entityId:"picked"});
    expect(decodeExactMeasurementV2(q,wire("measure_curve_length",{entityId:"picked",metres:5}),lease)).toEqual({kind:"length",metres:5});
    expect(decodeExactMeasurementV2(q,wire("measure_curve_length",{entityId:"other",metres:5}),lease)).toBeUndefined();
    expect(decodeExactMeasurementV2(q,wire("measure_curve_length",{entityId:"picked",metres:0}),lease)).toBeUndefined();
    expect(decodeExactMeasurementV2(q,wire("measure_curve_length",{entityId:"picked",metres:5}),{...lease,revision:8})).toBeUndefined();
  });
  it("represents an angle using only four authored SI points and validates returned radians",()=>{
    const points={from1:vec(0,0,0),to1:vec(1,0,0),from2:vec(1,2,3),to2:vec(1,3,3)};
    const q=prepareExactMeasurementV2(lease,{kind:"angle",...points})!;
    expect(JSON.parse(q.request)).toEqual({protocolVersion:2,documentId:"measure",expectedRevision:7,op:"measure_angle",...points});
    expect(decodeExactMeasurementV2(q,wire("measure_angle",{radians:Math.PI/2,degrees:90}),lease)).toEqual({kind:"angle",radians:Math.PI/2,degrees:90});
    expect(decodeExactMeasurementV2(q,wire("measure_angle",{radians:Math.PI/2,degrees:120}),lease)).toBeUndefined();
    expect(prepareExactMeasurementV2(lease,{kind:"angle",...points,to1:vec(0,Infinity,0)})).toBeUndefined();
  });
});

it("accepts four distinct world-angle fields and never calculates in the parser",()=>{
  expect(exactAngleInputV2("To1=1000mm,0,0 from2=0,0,0 to2=0,3,0 from1=0,0,0")).toEqual(
    {kind:"angle",from1:vec(0,0,0),to1:vec(1,0,0),from2:vec(0,0,0),to2:vec(0,3,0)});
  expect(exactAngleInputV2("From1=0,0,0 To1=1,0,0 From2=0,0,0 From1=0,1,0")).toBeUndefined();
  expect(exactAngleInputV2("From1=0,0,0 To1=1,0,0 From2=0,0,0 To2=0,1,0 Extra=7")).toBeUndefined();
});

it("maps bare coordinates in document units, explicit suffixes override; rejects invalid or degenerate legs",()=>{
  const form="From1=0,0,0 To1=1000,0,0 From2=0,0,0 To2=1000,1m,0";
  expect(exactAngleInputV2(form,"mm")).toEqual({kind:"angle",from1:vec(0,0,0),to1:vec(1,0,0),from2:vec(0,0,0),to2:vec(1,1,0)});
  expect(exactAngleInputV2(form,"m")?.to2).toEqual(vec(1000,1,0));
  expect(exactAngleInputV2("From1=0,0,0 To1=0,0,0 From2=0,0,0 To2=0,1m,0","mm")).toBeUndefined();
  expect(exactAngleInputV2("From1=0,0,0 To1=1,0,0 From2=0,0,0 To2=NaN,0,0","mm")).toBeUndefined();
  expect(prepareExactMeasurementV2(lease,{kind:"angle",from1:vec(0,0,0),to1:vec(0,0,0),from2:vec(0,0,0),to2:vec(1,0,0)})).toBeUndefined();
});
