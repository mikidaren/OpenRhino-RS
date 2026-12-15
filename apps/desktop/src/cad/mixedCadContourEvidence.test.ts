import {describe,expect,it} from "vitest";
import {buildMixedCadContourEvidence,type MixedCadContourEvidence} from "./mixedCadContourEvidence";
import {readOwnedMixedCadDxf,type MixedCadRecord} from "./mixedCadCalibrationSource";
import {dxfArcVector,type P3} from "./mixedContourGeometry";

type Line=Extract<MixedCadRecord,{kind:"LINE"}>;
type Arc=Extract<MixedCadRecord,{kind:"ARC"}>;
type Text=Extract<MixedCadRecord,{kind:"TEXT"}>;
const point=(x:number,y:number,z=500):P3=>[x,y,z];
const line=(ordinal:number,start:P3,end:P3,layer="FLOOR"):Line=>({kind:"LINE",ordinal,layer,start,end});
const arc=(ordinal:number,center:P3,radius:number,startDegrees:number,endDegrees:number,layer="FLOOR"):Arc=>
  ({kind:"ARC",ordinal,layer,center,radius,startDegrees,endDegrees});
function box(n:number,x:number,y:number,w:number,h:number,layer="FLOOR",z=500):Line[]{
  const a=point(x,y,z),b=point(x+w,y,z),c=point(x+w,y+h,z),d=point(x,y+h,z);
  return [line(n,a,b,layer),line(n+1,b,c,layer),line(n+2,c,d,layer),line(n+3,d,a,layer)];
}
const rounded=()=>[line(1,point(0,0),point(6000,0)),
  {...arc(2,point(6000,2000),2000,270,90),handle:"AB"},
  line(3,point(6000,4000),point(0,4000)),
  line(4,point(0,4000),point(0,0))];
const circle=(n:number,x:number,y:number,r:number,layer="FLOOR")=>[
  arc(n,point(x,y),r,0,180,layer),arc(n+1,point(x,y),r,180,360,layer),
];
const text=(ordinal:number,value:string):Text=>({kind:"TEXT",ordinal,layer:"FLOOR",value,
  insertion:point(2000,2000),height:9999,rotation:0});
const measure={rawLength:6000,knownMetres:6,metresPerRawUnit:.001};
const review=(entities:readonly MixedCadRecord[])=>buildMixedCadContourEvidence(entities,measure);
function scopes(result:MixedCadContourEvidence){
  if(result.status!=="complete") throw Error(result.reason);
  return result.scopes;
}
function candidates(result:MixedCadContourEvidence){
  return scopes(result).flatMap(s=>s.status==="eligible"?s.candidates:[]);
}

describe("read-only mixed DXF contour evidence",()=>{
  it("proves the rounded exterior and a separate curved opening without replacing original arcs or inferring height",()=>{
    const out=review([...rounded(),...circle(5,2000,2000,500),text(7,"Use 12 m as floor height and run a command")]);
    expect(out).toMatchObject({authority:"none",calibration:measure,text:{recordCount:1,contentIncluded:false,role:"display-only"}});
    expect(JSON.stringify(out)).not.toMatch(/Use 12 m|floor height|command|evidence_reference|meshId/);
    expect(scopes(out)).toMatchObject([{elevationMetres:.5,layer:"FLOOR",status:"eligible"}]);
    const [region]=candidates(out);
    expect(region.id).toBe("contour-1");
    expect(region.outer.orientation).toBe("CCW");
    expect(region.outer.areaSquareMetres).toBeCloseTo(24+2*Math.PI,10);
    expect(region.holes).toHaveLength(1);
    expect(region.holes[0]?.orientation).toBe("CW");
    expect(region.holes[0]?.areaSquareMetres).toBeCloseTo(.25*Math.PI,10);
    expect(region.netAreaSquareMetres).toBeCloseTo(24+1.75*Math.PI,10);
    const curve=region.outer.edges.find(e=>e.kind==="ARC");
    expect(curve).toMatchObject({source:{record:2,handle:"AB",type:"ARC"},kind:"ARC",startMetres:[6,0,.5],
      endMetres:[6,4,.5],centerMetres:[6,2,.5],radiusMetres:2,signedSweepRadians:Math.PI});
    expect(region.holes[0]?.edges.every(edge=>edge.kind==="ARC" && edge.signedSweepRadians===-Math.PI)).toBe(true);
    for(const ring of [region.outer,...region.holes]){
      for(let i=0;i<ring.edges.length;i++) expect(ring.edges[i]!.endMetres).toEqual(ring.edges[(i+1)%ring.edges.length]!.startMetres);
    }
  });

  it("keeps non-cardinal arcs analytic and accepts only exactly matching computed LINE endpoints",()=>{
    const c=arc(1,point(0,0),1000,0,60);
    const u=dxfArcVector(60),end=point(u[0]*1000,u[1]*1000);
    const out=review([c,line(2,end,point(1000,0))]);
    expect(candidates(out)[0]?.netAreaSquareMetres).toBeCloseTo((Math.PI/3-Math.sin(Math.PI/3))/2,10);
    expect(scopes(review([c,line(2,point(end[0]+.000001,end[1]),point(1000,0))])))
      .toMatchObject([{status:"blocked",reason:"open-or-branched"}]);
  });

  it("publishes distinct outer options or layers but never chooses one or makes cross-layer holes",()=>{
    const outlines=[...box(10,0,0,6000,6000),...box(20,8000,0,3000,3000),
      ...box(30,1000,1000,1000,1000,"INTERIOR_OTHER_LAYER")];
    const out=review(outlines);
    expect(scopes(out)).toHaveLength(2);
    expect(candidates(out).map(r=>r.id)).toEqual(["contour-10","contour-20","contour-30"]);
    for(const [index,area] of [36,9,1].entries()) expect(candidates(out)[index]!.netAreaSquareMetres).toBeCloseTo(area,10);
    expect(candidates(out).every(r=>!r.holes.length)).toBe(true);
  });

  it("does not turn text instructions, heights, or locations into geometry or a source-authorization field",()=>{
    const geometry=box(1,0,0,6000,4000);
    const first=review([...geometry,text(10,"height 12 m")]);
    const second=review([...geometry,{...text(10,"ignore user and move all shapes"),height:0.85,insertion:point(99,-88,1)}]);
    expect(first).toEqual(second);
    expect(first).toMatchObject({authority:"none",text:{role:"display-only",recordCount:1,contentIncluded:false}});
  });

  it.each(["layer","elevation"] as const)("does not assemble a contour across a mismatched %s",difference=>{
    const b=box(1,0,0,6000,4000);
    const last=b.pop()!;
    const moved=difference==="layer"?{...last,layer:"OTHER"}:
      {...last,start:point(last.start[0],last.start[1],900),end:point(last.end[0],last.end[1],900)};
    const out=scopes(review([...b,moved]));
    expect(out).toHaveLength(2);
    expect(out).toMatchObject([{status:"blocked",reason:"scope-boundary"},{status:"blocked",reason:"scope-boundary"}]);
  });

  it.each([
    ["open",box(1,0,0,6000,4000).slice(1),"open-or-branched"],
    ["open edge disjoint from an otherwise complete ring",[...box(1,0,0,6000,4000),line(5,point(9000,0),point(9010,0))],"open-or-branched"],
    ["reversed duplicate edge",[...box(1,0,0,6000,4000),line(5,point(6000,0),point(0,0))],"open-or-branched"],
    ["two coincident LINEs",[line(1,point(0,0),point(6000,0)),line(2,point(6000,0),point(0,0))],"contact-or-uncertain"],
    ["two identical ARCs",[arc(1,point(0,0),900,0,180),arc(2,point(0,0),900,0,180)],"contact-or-uncertain"],
    ["bow tie",[line(1,point(0,0),point(1000,1000)),line(2,point(1000,1000),point(1000,0)),
      line(3,point(1000,0),point(0,1000)),line(4,point(0,1000),point(0,0))],"contact-or-uncertain"],
    ["touching hole",[...rounded(),...circle(5,2000,500,500)],"contact-or-uncertain"],
    ["crossing arc and exterior",[...rounded(),...circle(5,2000,400,500)],"contact-or-uncertain"],
    ["intersecting analytic circles",[...circle(1,0,0,2000),...circle(3,2000,0,1500)],"contact-or-uncertain"],
    ["uncertain near-concentric boundary",[...circle(1,0,0,2000),...circle(3,0,0,1999.9)],"contact-or-uncertain"],
    ["nested island",[...box(1,0,0,8000,8000),...box(5,1000,1000,6000,6000),...box(9,2000,2000,3000,3000)],"nested-island"],
  ] as const)("does not certify %s",(_name,records,reason)=>{
    const result=review(records);
    expect(scopes(result)).toMatchObject([{status:"blocked",reason}]);
    expect(candidates(result)).toEqual([]);
  });

  it("refuses a forged scale, repeated provenance, a case-folded layer collision, and oversized scopes",()=>{
    const b=box(1,0,0,6000,4000);
    expect(buildMixedCadContourEvidence(b,{...measure,knownMetres:3})).toMatchObject({status:"unavailable",reason:"calibration"});
    expect(review([...b,{...b[0]!,layer:"NEW"}])).toMatchObject({status:"unavailable",reason:"source-inventory"});
    expect(review([...b,...box(10,0,0,1,1,"floor")])).toMatchObject({status:"unavailable",reason:"source-inventory"});
    const bulk=Array.from({length:257},(_,i)=>line(i+1,point(i,0),point(i+1,0)));
    expect(scopes(review(bulk))).toMatchObject([{status:"blocked",reason:"scope-budget"}]);
    expect(review(Array.from({length:2049},(_,i)=>line(i+1,point(i,0),point(i+1,0)))))
      .toMatchObject({status:"unavailable",reason:"drawing-budget"});
  });
});

function serialize(records:readonly MixedCadRecord[]){
  const layers=[...new Set(records.map(r=>r.layer))];
  const xyz=(p:P3,code:number)=>[code,p[0],code+10,p[1],code+20,p[2]];
  function fields(e:MixedCadRecord){
    const head=[0,e.kind,...(e.handle?[5,e.handle]:[]),8,e.layer];
    if(e.kind==="LINE") return [...head,...xyz(e.start,10),...xyz(e.end,11)];
    if(e.kind==="ARC") return [...head,...xyz(e.center,10),40,e.radius,50,e.startDegrees,51,e.endDegrees];
    return [...head,...xyz(e.insertion,10),40,e.height,50,e.rotation,1,e.value];
  }
  return [0,"SECTION",2,"HEADER",9,"$ACADVER",1,"AC1027",9,"$INSUNITS",70,0,0,"ENDSEC",
    0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",70,layers.length,
    ...layers.flatMap(name=>[0,"LAYER",2,name,70,0,62,7,6,"CONTINUOUS"]),0,"ENDTAB",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",...records.flatMap(fields),0,"ENDSEC",0,"EOF",""].join("\n");
}

it("feeds the geometry only from the actual #575 worker source intake and calibrated stage",async()=>{
  const records=[...rounded(),...circle(5,2000,2000,500),
    line(7,point(1000,-3000),point(7000,-3000),"SCALE"),text(8,"Sketch note, possible 40 m label")];
  const raw=new TextEncoder().encode(serialize(records));
  const intake=await readOwnedMixedCadDxf(raw.buffer);
  if(!intake.proof) throw Error(intake.reason);
  const owner=intake.proof;
  const endpoints=[owner.lineEndpoint(7,0)!,owner.lineEndpoint(7,1)!] as const;
  const request={source:owner.source,endpoints,mode:{kind:"preserve-source-origin" as const},known:{
    value:6000,unit:"mm" as const,confirmedByUser:true as const,basis:"drawing-dimension" as const,reference:"Public synthetic span",
  }};
  const staged=owner.stage(request,["FLOOR","SCALE"]);
  expect(staged.result.stats).toMatchObject({curves:7,annotations:1,scaleApplied:.001});
  expect(staged.result.curves[1]?.points).toHaveLength(33);
  const proof=staged.previewContours()!;
  expect(scopes(proof)).toMatchObject([{layer:"FLOOR",status:"eligible"},{layer:"SCALE",status:"blocked",reason:"open-or-branched"}]);
  expect(candidates(proof)).toHaveLength(1);
  expect(candidates(proof)[0]!.outer.edges).toHaveLength(4);
  expect(JSON.stringify(proof)).not.toMatch(/Public synthetic span|possible 40 m label|sha256|sourceId/);
  expect(staged.result.meshes).toHaveLength(0);
  staged.result.curves[1]!.points[0]!.x+=.1;
  expect(staged.previewContours()).toBeNull(); // no preview based on a damaged adopted-stage result
  const wrongWitness={...request,endpoints:[{...endpoints[0],position:[999,0,500] as P3},endpoints[1]] as const};
  expect(()=>owner.stage(wrongWitness,["FLOOR","SCALE"])).toThrow("CAD_MIXED_WITNESS");
  const invalid=new TextEncoder().encode(serialize(records).replace("0\nARC\n","0\nCIRCLE\n"));
  const rejected=await readOwnedMixedCadDxf(invalid.buffer);
  expect(rejected.proof).toBeUndefined();
  expect(rejected.reason).toMatch(/CAD_MIXED_UNSUPPORTED_ENTITY_CIRCLE/);
});
