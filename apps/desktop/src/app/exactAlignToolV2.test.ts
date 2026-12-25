import {describe,expect,it,vi} from "vitest";
import {createExactAlignToolV2,type AlignCommandV2} from "./exactAlignToolV2";
import type {ExactMoveFrameV2} from "./exactTwoPointMoveV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {WORLD_TOP_CPLANE,WORLD_FRONT_CPLANE} from "../viewport/cplane";

function fixture(){
  let frame:ExactMoveFrameV2={owner:{},documentId:"d",revision:4,viewportGeneration:3,cplane:structuredClone(WORLD_TOP_CPLANE)};
  let ids=["a","b"],hasCurve=false;
  const execute=vi.fn(async(_lease:ExactAuthoringLeaseV2,_cmd:AlignCommandV2)=>({kind:"published" as const,revision:5}));
  const tool=createExactAlignToolV2({execute,read:()=>({frame,selection:{
    bodies:ids.map(bodyId=>({bodyId})),targets:ids.map(id=>({kind:"entity" as const,id})),curves:hasCurve?[{entityId:"foreign"}]:[],
  }})});
  return {tool,execute,frame:()=>frame,select:(newIds:string[])=>{ids=newIds;},curve:()=>{hasCurve=true;},
    change:(fields:Partial<ExactMoveFrameV2>)=>{frame={...frame,...fields};}};
}
describe("native World Top Align helper (no UI binding)",()=>{
  it.each([
    ["Left","x","min"],["Right","x","max"],["Bottom","y","min"],["Top","y","max"],
    ["HorizCenter","y","center"],["VertCenter","x","center"],
  ])("stages full selection then %s, not geometry; submits one batch",async(label,axis,anchor)=>{
    const f=fixture();expect(f.tool.start()).toMatchObject({stage:"selection"});
    expect(f.tool.chooseMode(label).kind).toBe("refused");
    expect((await f.tool.reference([5,8,9],f.frame())).kind).toBe("refused");
    expect(f.tool.confirmSelection()).toMatchObject({stage:"mode"});
    expect(f.tool.chooseMode("Concentrate").kind).toBe("refused");
    expect(f.tool.chooseMode(label)).toMatchObject({stage:"reference"});
    expect(f.tool.guide([5,8,9],f.frame())).toEqual(axis==="x"
      ? {origin:[5,0,0],direction:[0,1,0]}
      : {origin:[0,8,0],direction:[1,0,0]});
    expect(f.execute).not.toHaveBeenCalled();
    const one=f.tool.reference([5,8,9],f.frame()),two=f.tool.reference([5,8,9],f.frame());
    expect((await one).kind).toBe("published");expect((await two).kind).toBe("refused");
    expect(f.execute.mock.calls).toEqual([[{documentId:"d",revision:4},{
      type:"transform_batch",targets:[{kind:"entity",id:"a"},{kind:"entity",id:"b"}],
      transform:{kind:"align",world_axis:axis,anchor,world_coordinate:axis==="x"?5:8},
    }]]);
    expect(f.tool.stage()).toBe("idle");
  });
  it("rejects a missing ID or empty native selection without dropping any targets",()=>{
    const f=fixture();f.tool.start();f.select([]);expect(f.tool.confirmSelection().kind).toBe("refused");
    f.select(["a","b"]);f.curve();expect(f.tool.confirmSelection().kind).toBe("refused");
    expect(f.execute).not.toHaveBeenCalled();
  });
  it("refuses a collinear basis even when its display name says World Top",()=>{
    const f=fixture();f.change({cplane:{...WORLD_FRONT_CPLANE,yAxis:[1,0,0],name:"World Top"}});
    expect(f.tool.start().kind).toBe("refused");expect(f.execute).not.toHaveBeenCalled();
  });
  it.each([[WORLD_FRONT_CPLANE,"Top","z",9],[{...WORLD_FRONT_CPLANE,xAxis:[0,1,0] as [number,number,number]},"Left","y",8]])("maps the active elevation CPlane for bodies/sheets/curves/points",async(cp,mode,axis,value)=>{
    const frame:ExactMoveFrameV2={owner:{},documentId:"doc",revision:1,viewportGeneration:2,cplane:cp as typeof WORLD_TOP_CPLANE};
    const execute=vi.fn(async()=>({kind:"published" as const,revision:2}));
    const ids=["solid","sheet","line","point"];const tool=createExactAlignToolV2({execute,read:()=>({frame,selection:{
      bodies:ids.slice(0,2).map(bodyId=>({bodyId})),curves:[{entityId:"line"}],points:[{entityId:"point"}],targets:ids.map(id=>({kind:"entity",id})),
    }})});tool.start();tool.confirmSelection();tool.chooseMode(String(mode));await tool.reference([5,8,9],frame);
    expect(execute).toHaveBeenCalledWith({documentId:"doc",revision:1},{type:"transform_batch",targets:ids.map(id=>({kind:"entity",id})),
      transform:{kind:"align",anchor:mode==="Top"?"max":"min",world_axis:axis,world_coordinate:value}});
  });
  it("uses the active tilted 3-point plane rather than the nearest world axis",async()=>{
    const f=fixture();f.change({cplane:{name:"Roof",origin:[4,1,2],xAxis:[.6,0,.8],yAxis:[0,1,0]}});
    f.tool.start();f.tool.confirmSelection();f.tool.chooseMode("Left");
    const guide=f.tool.guide([7,4,6],f.frame())!;expect(guide.direction).toEqual([0,1,0]);
    expect(guide.origin).toEqual([7,1,6]);await f.tool.reference([7,4,6],f.frame());
    expect(f.execute.mock.calls[0]![1].transform).toEqual({kind:"align_along",world_direction:{x:.6,y:0,z:.8},
      world_reference:{x:7,y:4,z:6},anchor:"min"});
  });
  it.each(["escape","revision","owner","selection","view","stalePoint"])("does not publish on %s",async(reason)=>{
    const f=fixture();f.tool.start();f.tool.confirmSelection();f.tool.chooseMode("Left");const before=f.frame();
    if(reason==="escape")f.tool.cancel();
    if(reason==="revision")f.change({revision:5});
    if(reason==="owner")f.change({owner:{}});
    if(reason==="selection")f.select(["a"]);
    if(reason==="view")f.change({viewportGeneration:4});
    const source=reason==="stalePoint"?{...before,viewportGeneration:2}:before;
    expect(f.tool.guide([5,0,0],source)).toBeUndefined();
    expect((await f.tool.reference([5,0,0],source)).kind).toBe("refused");expect(f.execute).not.toHaveBeenCalled();
  });
});
