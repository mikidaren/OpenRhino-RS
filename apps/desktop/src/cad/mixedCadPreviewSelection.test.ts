import {expect,it} from "vitest";
import {prepareMixedCadCalibrationSource} from "./mixedCadCalibrationSource";
import {createMixedCadPreviewSelection,mixedCadTopViewport} from "./mixedCadPreviewSelection";
import type {CadRawTopView} from "./cadEndpointAperture";
import fixture from "./fixtures/calibration-line-arc-text.dxf?raw";

const layers=["WITNESS","CURVES","NOTES"];
const encode=(s:string)=>new TextEncoder().encode(s);
const open=(s=fixture)=>prepareMixedCadCalibrationSource(encode(s));
const rawLine=(layer:string,x:number,y:number,u:number,v:number,z:number)=>
  [0,"LINE",8,layer,10,x,20,y,30,z,11,u,21,v,31,z].join("\n");
const append=(s:string,...records:string[])=>s.replace("0\nENDSEC\n0\nEOF",records.join("\n")+"\n0\nENDSEC\n0\nEOF");
const view:CadRawTopView={rawAnchorXY:[2000,1500],anchorCssXY:[40,130],cssWidth:620,cssHeight:350,cssPxPerRawUnit:.08};
function hit<T extends {kind:string}>(value:T):Extract<T,{kind:"unique"}> {
  if (value.kind!=="unique") throw Error("Expected unique endpoint, got "+value.kind);
  return value as Extract<T,{kind:"unique"}>;
}

it("stages the same original LINE despite ARC and TEXT ordinals, using nominal verified source receipts",async()=>{
  const prepared=await open();
  const adapter=createMixedCadPreviewSelection(prepared,layers)!;
  expect(adapter.lines.map(l=>l.ordinal)).toEqual([2]);
  expect(adapter.forPage([1,2])).toBeNull(); // ARC ordinals cannot be listed as LINE witnesses.
  expect(adapter.forPage([2,2])).toBeNull();
  const page=adapter.forPage([2])!;
  expect(page.named(view,1,0).kind).toBe("off-page");
  expect(page.named(view,3,1).kind).toBe("off-page");
  // Even a click on the original ARC start (visual context) does not fabricate a LINE.
  const arc=prepared.records[0];
  if (arc.kind!=="ARC") throw Error("Unexpected source fixture");
  const angle=arc.startDegrees*Math.PI/180;
  expect(page.pointer({...view,rawAnchorXY:[
    arc.center[0]+arc.radius*Math.cos(angle),arc.center[1]+arc.radius*Math.sin(angle),
  ]},[40,130]).kind).toBe("none");
  const a=hit(page.pointer(view,[47,130])), b=hit(page.named(view,2,1));
  expect(a.endpoint.source).toBe(prepared.source);
  expect(b.endpoint.source).toBe(prepared.source);
  expect([a.endpoint.entityPath,b.endpoint.entityPath]).toEqual([[2],[2]]);
  expect([a.endpoint.endpoint,b.endpoint.endpoint]).toEqual([0,1]);
  const pair=adapter.pair(a,b);
  if(!pair.ok) throw Error(pair.reason);
  expect(prepared.stage({source:prepared.source,endpoints:pair.endpoints,mode:{kind:"preserve-source-origin"},
    known:{basis:"drawing-dimension",reference:"Synthetic known length",unit:"m",value:6,confirmedByUser:true}},
    layers).result.stats).toMatchObject({curves:2,annotations:1,scaleApplied:.001});
  expect(adapter.pair(a,hit(page.named(view,2,0)))).toEqual({ok:false,reason:"same-endpoint"});
});

it("keeps an off-page eligible twin ambiguous, including keyboard, but a deliberately excluded layer is not counted",async()=>{
  const prepared=await open(append(fixture,rawLine("CURVES",2000,1500,3000,3000,800)));
  const selection=createMixedCadPreviewSelection(prepared,layers)!;
  expect(selection.lines.map(l=>l.ordinal)).toEqual([2,4]);
  const a=selection.forPage([2])!, b=selection.forPage([4])!;
  expect(a.pointer(view,[40,130]).kind).toBe("ambiguous");
  expect(a.named(view,2,0).kind).toBe("ambiguous");
  expect(b.named(view,4,0).kind).toBe("ambiguous");
  expect(b.pointer(view,[520,130]).kind).toBe("off-page");
  expect(b.named(view,2,1).kind).toBe("off-page");
  const filtered=createMixedCadPreviewSelection(prepared,["WITNESS"])!;
  expect(filtered.forPage([4])).toBeNull();
  expect(hit(filtered.forPage([2])!.pointer(view,[40,130])).endpoint.entityPath).toEqual([2]);
  expect(createMixedCadPreviewSelection(prepared,["missing"])).toBeNull();
});

it("revokes picked receipts at a new source/layer scope, without tying witnesses to the page or resize",async()=>{
  const prepared=await open(append(fixture,rawLine("CURVES",2200,-950,4900,-950,750)));
  const old=createMixedCadPreviewSelection(prepared,layers)!;
  const a=hit(old.forPage([2])!.named(view,2,1));
  const b=hit(old.forPage([4])!.named(view,4,0));
  expect(old.pair(a,b).ok).toBe(true); // different pages, same active original scope
  const layered=createMixedCadPreviewSelection(prepared,["WITNESS"])!;
  expect(layered.pair(a,b)).toEqual({ok:false,reason:"foreign-pick"});
  expect(old.pair({...a},b)).toEqual({ok:false,reason:"foreign-pick"});
  const copied=await open(append(fixture,rawLine("CURVES",2200,-950,4900,-950,750)));
  expect(copied.source.sha256).toBe(prepared.source.sha256);
  expect(copied.source).not.toBe(prepared.source);
  expect(createMixedCadPreviewSelection(copied,layers)!.pair(a,b)).toEqual({ok:false,reason:"foreign-pick"});
});

it("rejects an apparent Top span across different elevations",async()=>{
  const prepared=await open(append(fixture,rawLine("CURVES",2200,-950,4900,-950,755)));
  const selection=createMixedCadPreviewSelection(prepared,layers)!;
  const page=selection.forPage([2,4])!;
  expect(selection.pair(hit(page.named(view,2,1)),hit(page.named(view,4,0))))
    .toEqual({ok:false,reason:"different-elevation"});
});

it("keeps 7 CSS px inside and 11 outside after a letterboxed resize at huge raw coordinates",async()=>{
  const sx=1e15,sy=-1e15;
  const raw=fixture.replace("10\n2000\n20\n1500",`10\n${sx}\n20\n${sy}`)
    .replace("11\n8000\n21\n1500",`11\n${sx+20}\n21\n${sy}`);
  const prepared=await open(raw);
  const selection=createMixedCadPreviewSelection(prepared,layers)!;
  const page=selection.forPage([2])!;
  const fit={rawAnchorXY:[sx,sy] as const,anchorSvgXY:[40,400] as const,svgUnitsPerRawUnit:30};
  const picks=[];
  for(const [width,k] of [[920,1.15],[408,.51]]){
    const rect={left:73,top:19,width,height:520}, m={a:k,b:0,c:0,d:k,e:86,f:28};
    const cssView=mixedCadTopViewport(fit,rect,m)!;
    const anchor=[13+40*k,9+400*k] as const;
    const at=hit(page.pointer(cssView,[anchor[0]+7,anchor[1]]));
    expect(at.endpoint.position).toEqual([sx,sy,750]);
    expect(at.markerCssXY[0]).toBeCloseTo(anchor[0],10);
    expect(at.markerCssXY[1]).toBeCloseTo(anchor[1],10);
    expect(page.pointer(cssView,[anchor[0]+11,anchor[1]]).kind).toBe("none");
    picks.push(at);
    expect(mixedCadTopViewport(fit,rect,{...m,b:.1})).toBeNull();
    expect(mixedCadTopViewport(fit,rect,{...m,d:k*2})).toBeNull();
  }
  expect(picks[0].id).toBe(picks[1].id);
  expect(selection.pair(picks[0],picks[1])).toEqual({ok:false,reason:"same-endpoint"});
});

it("retains the actual raw ordinal of a late visible LINE in 10000 other mixed source rows",async()=>{
  const rows=Array.from({length:9997},(_,i)=>rawLine("WITNESS",x(i),y(i),x(i)+2,y(i)+3,750));
  function x(i:number){return 20_000+(i%1000)*15;}
  function y(i:number){return 20_000+Math.floor(i/1000)*300;}
  const target=rawLine("CURVES",1e6,1e6,1e6+100,1e6,750);
  const prepared=await open(append(fixture,...rows,target));
  const selection=createMixedCadPreviewSelection(prepared,layers)!;
  const ordinal=10001;
  const displayed=selection.forPage([ordinal])!;
  const zoom:CadRawTopView={...view,rawAnchorXY:[1e6,1e6],cssPxPerRawUnit:2};
  const a=hit(displayed.pointer(zoom,[40,130])), b=hit(displayed.named(zoom,ordinal,1));
  expect(a.endpoint.entityPath).toEqual([ordinal]);
  expect(b.endpoint.position).toEqual([1e6+100,1e6,750]);
  expect(selection.pair(a,b).ok).toBe(true);
});
