import {describe,expect,it} from "vitest";
import {decodeExactMeasurementV2,prepareExactMeasurementV2} from "./exactMeasurementV2";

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
