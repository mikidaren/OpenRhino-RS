import { expect, it } from "vitest";
import { closedLineLoops, MAX_LOOP_LINE_EDGES, MAX_LOOP_SCOPE_LINES, type ModelLineEvidence } from "./closedLineLoops";

type Pt = ModelLineEvidence["start"];
const ab = (id:string,start:Pt,end:Pt,layer="Model") => ({id,layer,start,end});
const ring = (id:string, points:readonly Pt[],layer="Model") =>
  points.map((p,i)=>ab(id+(i+1),p,points[(i+1)%points.length],layer));
const box = (id:string,x=0,y=0,z=0,layer="Model",d=2) => ring(id,[[x,y,z],[x+d,y,z],[x+d,y+d,z],[x,y+d,z]],layer);
const reverse = (line:ModelLineEvidence) => ({...line,start:line.end,end:line.start});

it("recovers the same CCW ring, geometric area and exact edge witnesses after shuffling and reversing",()=>{
  const lines=box("E");
  const expected={layer:"Model",elevation:0,points:[[0,0,0],[2,0,0],[2,2,0],[0,2,0]],
    objectIds:["E1","E2","E3","E4"],areaModelUnitsSquared:4};
  expect(closedLineLoops(lines).loops).toEqual([expected]);
  expect(closedLineLoops([reverse(lines[2]),lines[0],reverse(lines[3]),lines[1]]).loops).toEqual([expected]);
  expect(closedLineLoops(lines.map(reverse).reverse()).loops).toEqual([expected]);
});

it("uses exact endpoint identity; a sub-micron gap, an open chain and a fork are not boundaries",()=>{
  const lines=box("E");
  expect(closedLineLoops(lines.slice(0,-1)).loops).toEqual([]);
  const hairline=[...lines.slice(0,-1),ab("E4",[0,2,0],[Number.EPSILON,0,0])];
  expect(closedLineLoops(hairline).loops).toEqual([]);
  const fork=closedLineLoops([...lines,ab("fork",[2,2,0],[3,3,0])]);
  expect(fork.loops).toEqual([]);
  expect(fork.rejected.topology).toBe(1);
  const touching=closedLineLoops([...lines,...box("T",2,2)]);
  expect(touching.loops).toEqual([]);
});

it("does not bridge layers or elevations and does not project a sloped source",()=>{
  const lines=box("E");
  expect(closedLineLoops([...lines.slice(0,-1),{...lines[3],layer:"Different"}]).loops).toEqual([]);
  expect(closedLineLoops([...lines.slice(0,-1),ab("sloped",[0,2,0],[0,0,1])])).toMatchObject({loops:[],ineligibleLines:1});
  const layers=closedLineLoops([...box("L",0,0,2),...box("A",0,0,2,"Other"),...box("U",0,0,7)]);
  expect(layers.loops.map(l=>[l.layer,l.elevation])).toEqual([["Model",2],["Model",7],["Other",2]]);
});

it("rejects duplicate edges, ambiguous source IDs, and zero-length branches",()=>{
  const lines=box("E");
  expect(closedLineLoops([...lines,ab("duplicate",[2,0,0],[0,0,0])]).loops).toEqual([]);
  expect(closedLineLoops([...lines,{...lines[0],layer:"Other"}]).loops).toEqual([]);
  expect(closedLineLoops([...lines,ab("zero",[0,0,0],[0,0,0])]).loops).toEqual([]);
  expect(closedLineLoops([...lines,ab("zero",[0,2,0],[0,2,0])]).loops).toEqual([]);
});

it("does not certify a crossed, folded back, or zero-area ring",()=>{
  const bow=ring("B",[[0,0,0],[4,4,0],[0,3,0],[2,0,0]]);
  const folded=ring("F",[[0,0,0],[3,0,0],[2,0,0],[2,2,0],[0,2,0]]);
  const flat=ring("Z",[[0,0,0],[2,0,0],[4,0,0]]);
  for (const bad of [bow,folded,flat]) {
    expect(closedLineLoops(bad)).toMatchObject({loops:[],rejected:{geometry:1}});
  }
  const straightKnot=ring("K",[[0,0,0],[1,0,0],[2,0,0],[2,2,0],[0,2,0]]);
  expect(closedLineLoops(straightKnot).loops[0]).toMatchObject({areaModelUnitsSquared:4,objectIds:["K1","K2","K3","K4","K5"]});
});

it("rejects nearby branch contacts, crossings and partial overlap even without a shared exact graph vertex",()=>{
  const lines=box("E");
  for (const foreign of [ab("T",[1,0,0],[1,-1,0]),ab("X",[1,-1,0],[1,1,0]),
    ab("overlap",[.5,0,0],[2.5,0,0]),ab("nested segment",[.1,0,0],[.9,0,0])]) {
    expect(closedLineLoops([...lines,foreign])).toMatchObject({loops:[],rejected:{interference:1}});
  }
  const outside=ab("outside",[.5,-Number.EPSILON,0],[1.5,-Number.EPSILON,0]);
  expect(closedLineLoops([...lines,outside]).loops).toHaveLength(1);
});

it("keeps nested evidence separate, leaves crossing lines on other layers out of scope, and keeps real area at survey coordinates",()=>{
  const large=1e12, tiny=.125;
  const outer=box("outer",large,-large,6,"Model",tiny);
  const inner=box("inner",large+.03125,-large+.03125,6,"Model",.0625);
  const foreign=ab("note",[large,-large,6],[large+.25,-large+.25,6],"Note");
  const report=closedLineLoops([...inner,foreign,...outer.map(reverse)]);
  expect(report.loops.map(l=>[l.objectIds,l.areaModelUnitsSquared])).toEqual([
    [["outer1","outer2","outer3","outer4"],.015625],[["inner1","inner2","inner3","inner4"],.00390625],
  ]);
});

it("keeps unrelated loops and remains deterministic across a large shuffled group",()=>{
  const background=Array.from({length:20_000},(_,i)=>{
    const x=10+i%200, y=10+Math.floor(i/200)*2;
    return ab("row"+i,[x,y,0],[x,y+.75,0]);
  });
  const valid=box("valid"), crossed=box("crossed",5,0), foreign=ab("X",[6,-1,0],[6,.5,0]);
  const all=[...background,...crossed,foreign,...valid];
  const expected=closedLineLoops(all);
  expect(expected.loops.map(l=>l.objectIds)).toEqual([["valid1","valid2","valid3","valid4"]]);
  expect(expected.rejected).toEqual({checkLimit:0,geometry:0,interference:1,scopeLimit:0,topology:20_001});
  expect(closedLineLoops(all.map(reverse).reverse())).toEqual(expected);
});

it("reports large loops beyond the bounded proof budget rather than guessing or dropping the rest",()=>{
  const n=MAX_LOOP_LINE_EDGES+1;
  const long=ring("long",Array.from({length:n},(_,i):Pt=>[20+Math.cos(i/n*2*Math.PI),Math.sin(i/n*2*Math.PI),0]));
  const validated=closedLineLoops([...long,...box("small")]);
  expect(validated.rejected.checkLimit).toBe(1);
  expect(validated.loops.map(l=>l.objectIds)).toEqual([["small1","small2","small3","small4"]]);
});

it("fails closed for an oversized layer-height scope but checks independent scopes",()=>{
  const one=ab("row",[10,10,0],[10,11,0]);
  const tooMany=Array.from({length:MAX_LOOP_SCOPE_LINES},()=>one);
  const report=closedLineLoops([...tooMany,...box("same"),...box("other",0,0,6)]);
  expect(report.rejected.scopeLimit).toBe(1);
  expect(report.loops.map(r=>r.objectIds)).toEqual([["other1","other2","other3","other4"]]);
});
