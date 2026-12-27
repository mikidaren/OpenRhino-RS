import {expect,it} from "vitest";
import {distanceReport,exactDistanceInputV2,explicitDistance} from "./distanceExplicit";
import {decodeExactMeasurementV2,prepareExactMeasurementV2} from "../app/exactMeasurementV2";

it("normalizes the existing named endpoint grammar directly to world metres, without requiring a CPlane",()=>{
  expect(exactDistanceInputV2(" To = 10100mm, 24, 30 From = 10.1, 2e1, 3m ")).toEqual({
    kind:"distance",start:{x:10.1,y:20,z:3},end:{x:10.1,y:24,z:30},
  });
  expect(exactDistanceInputV2("From=1ft,1in,-2cm To=0,0,0")).toEqual({
    kind:"distance",start:{x:0.3048,y:0.0254,z:-0.02},end:{x:0,y:0,z:0},
  });
  expect(explicitDistance("To=13,24,30 From=10,20,30")?.length).toBe(5);
  expect(distanceReport([0,0,0],[0,0,1],1,"mm")).toContain("1000 mm");
});

it.each(["", "10,20,30 13,24,30", "From=0,0,0", "To=0,0,0 To=1,2,3",
  "From=0,0 To=1,2,3", "From=0,,0 To=1,2,3", "From=0,0,0 To=1,2,3,4",
  "From=NaN,0,0 To=1,2,3", "From=1e309,0,0 To=1,2,3", "From=0,0,0 To=1,2,3 CS=CPlane",
  "From=w0,0,0 To=1,2,3", "From=r0,0,0 To=1,2,3", "From=0,0,0 To=1,2,3;Box"])
("refuses unsupported, missing, malformed or unlabelled endpoints: %s",raw=>{
  expect(exactDistanceInputV2(raw)).toBeNull();
});

it("never makes the legacy local length authoritative for exact requests",()=>{
  const raw="From=-1e308,0,0 To=1e308,0,0";
  expect(explicitDistance(raw)).toBeNull();
  // Finite operands are representable; only the Rust query may certify/reject their distance.
  expect(exactDistanceInputV2(raw)).toEqual({kind:"distance",start:{x:-1e308,y:0,z:0},end:{x:1e308,y:0,z:0}});
});

it("uses the existing same-lease read-only v2 query contract and rejects later or foreign receipts",()=>{
  const query=exactDistanceInputV2("From=0,0,0 To=3,4,0")!;
  const lease={documentId:"measured-doc",revision:7};
  const plan=prepareExactMeasurementV2(lease,query)!;
  expect(JSON.parse(plan.request)).toEqual({protocolVersion:2,documentId:"measured-doc",expectedRevision:7,op:"execute",
    command:{type:"distance",start:{x:0,y:0,z:0},end:{x:3,y:4,z:0}}});
  const wire={ok:true,protocolVersion:2,documentId:"measured-doc",revision:7,
    result:{op:"execute",reply:{revision:7,base_revision:7,output:{kind:"distance",metres:5}}}};
  expect(decodeExactMeasurementV2(plan,wire,lease)).toEqual({kind:"distance",metres:5});
  expect(decodeExactMeasurementV2(plan,wire,{...lease,revision:8})).toBeUndefined();
  expect(decodeExactMeasurementV2(plan,wire,{...lease,documentId:"foreign"})).toBeUndefined();
  expect(decodeExactMeasurementV2(plan,{...wire,revision:8},lease)).toBeUndefined();
});

it("preserves coincident explicit points for Rust, where zero is a valid distance",()=>{
  expect(exactDistanceInputV2("From=0,0,0 To=0,0,0")).toEqual({kind:"distance",start:{x:0,y:0,z:0},end:{x:0,y:0,z:0}});
});
it("uses document units for native named Distance when supplied, including equivalent metres and feet",()=>{
  const from={x:0,y:0,z:0};
  expect(exactDistanceInputV2("From=0,0,0 To=3000,4000,0","mm")).toEqual({kind:"distance",start:from,end:{x:3,y:4,z:0}});
  expect(exactDistanceInputV2("From=0,0,0 To=3,4,0","m")).toEqual({kind:"distance",start:from,end:{x:3,y:4,z:0}});
  const ft=exactDistanceInputV2("From=0,0,0 To=3ft,4ft,0","mm")!;
  const bareFt=exactDistanceInputV2("From=0,0,0 To=3,4,0","ft")!;
  expect(bareFt).toEqual(ft);
  const sameMetres=exactDistanceInputV2("From=0,0,0 To=9.84251968503937,13.12335958005249,0","ft")!;
  expect(sameMetres.end.x).toBeCloseTo(3,12);
  expect(sameMetres.end.y).toBeCloseTo(4,12);
  expect(explicitDistance("From=0,0,0 To=3,4,0")?.length).toBe(5);
});
