import {describe, expect, it, vi} from "vitest";
import {createOrderedBooleanV2, isOrderedBooleanNameV2} from "./orderedBooleanV2";
import type {M2ToolPorts} from "./m2ToolPortsV2";
import type {EditHit} from "./orderedExactEditV2";

const xyz = (x:number,y:number,z:number)=>({x,y,z});
const frame={origin:xyz(0,0,0),x_axis:xyz(1,0,0),y_axis:xyz(0,1,0),normal:xyz(0,0,1)};
const lease={documentId:"d",revision:3};
const hit=(id:string,kind:EditHit["kind"]="body",owns=()=>true):EditHit=>({id,kind,owns});
function setup(initial:EditHit[]=[]){
  let current:typeof lease|undefined=lease, selection=initial;
  const reports:[string,string][]=[];
  const stageBoolean=vi.fn((_request:unknown)=>true);
  const setBooleanSelection=vi.fn((hits:readonly EditHit[])=>{selection=[...hits];});
  const p={current:()=>current,selected:()=>selection,clear:vi.fn(),mint:vi.fn(()=>"fresh"),session:()=>null,setSession:vi.fn(),
    peek:vi.fn(async()=>undefined),paint:vi.fn(),execute:vi.fn(async()=>({kind:"published"})),
    report:(level:"info"|"error"|"result",msg:string)=>{reports.push([level,msg]);},stageBoolean,setBooleanSelection};
  const t=createOrderedBooleanV2(p);
  return {p,t,reports,start:(name:string,raw="")=>t.start(name,raw,"mm",frame),expire:()=>{current=undefined;},stageBoolean,
    ids:()=>selection.map(h=>h.id)};
}
const last=(rows:[string,string][])=>rows[rows.length-1]?.[1]??"";
describe("ordered exact boolean replacement",()=>{
  it("marquee Union stages all four highlighted picks in the actual map order, including Ctrl subtract and Shift add",async()=>{
    const f=setup();f.start("BooleanUnion");
    f.t.pickGroup!([hit("a"),hit("b"),hit("c")],"replace");
    f.t.pickGroup!([hit("b")],"remove");f.t.pickGroup!([hit("d"),hit("e")],"add");
    expect(f.ids()).toEqual(["a","c","d","e"]);expect(f.stageBoolean).not.toHaveBeenCalled();
    await f.t.finish();
    expect(f.stageBoolean).toHaveBeenCalledOnce();
    expect(f.stageBoolean.mock.calls[0][0]).toMatchObject({name:"BooleanUnion",lease,command:{type:"boolean_many",operation:"union",operands:["a","c","d","e"]}});
    expect(f.p.execute).not.toHaveBeenCalled();expect(f.t.active()).toBe(false);
  });
  it.each(["BooleanUnion","BooleanDifference","BooleanIntersection","BooleanSplit"])("preselected pair %s stages replacement rather than directly executing",async name=>{
    const f=setup([hit("b"),hit("a")]);f.start(name);
    expect(f.stageBoolean).toHaveBeenCalledOnce();expect(f.p.execute).not.toHaveBeenCalled();
    const cmd=name==="BooleanUnion"?{type:"boolean_many",operation:"union",operands:["b","a"]}:{
      type:"boolean_sets",operation:name.slice("Boolean".length).toLowerCase(),targets:["b"],tools:["a"]};
    expect(f.stageBoolean.mock.calls[0][0]).toMatchObject({name,lease,command:cmd});
  });
  it("preselected three cutters remain ordered, not truncated to a binary pair",()=>{
    const f=setup([hit("wall"),hit("window1"),hit("window2"),hit("window3")]);
    f.start("BooleanDifference");
    expect(f.stageBoolean.mock.calls[0][0]).toMatchObject({command:{type:"boolean_sets",operation:"difference",targets:["wall"],tools:["window1","window2","window3"]}});
  });
  it.each(["BooleanDifference","BooleanIntersection","BooleanSplit"])("preserves both groups and highlights second-stage operands for %s",async name=>{
    const f=setup();f.start(name);f.t.pick(hit("a"));f.t.pick(hit("b"));
    expect(f.ids()).toEqual(["a","b"]);await f.t.finish();
    expect(f.stageBoolean).not.toHaveBeenCalled();
    f.t.pickGroup!([hit("c"),hit("d")],"replace");f.t.pick(hit("e"));
    expect(f.ids()).toEqual(["a","b","c","d","e"]);
    f.t.pickGroup!([hit("c")],"remove");f.t.pickGroup!([hit("f")],"add");
    expect(f.ids()).toEqual(["a","b","d","e","f"]);
    await f.t.finish();
    expect(f.stageBoolean.mock.calls[0][0]).toMatchObject({command:{type:"boolean_sets",operation:name.slice(7).toLowerCase(),targets:["a","b"],tools:["d","e","f"]}});
    expect(f.p.execute).not.toHaveBeenCalled();
  });
  it("single preselected target advances to cutters for Difference; click cutter(s), Enter -> stage",async()=>{
    const f=setup([hit("wall")]);f.start("BooleanDifference");
    expect(last(f.reports)).toContain("cutting");
    f.t.pick(hit("c1"));f.t.pick(hit("c2"));await f.t.finish();
    expect(f.stageBoolean.mock.calls[0][0]).toMatchObject({command:{type:"boolean_sets",operation:"difference",targets:["wall"],tools:["c1","c2"]}});
  });
  it("single preselected Union can add more picks, Enter stages all",async()=>{
    const f=setup([hit("a")]);f.start("BooleanUnion");f.t.pick(hit("b"));f.t.pick(hit("c"));await f.t.finish();
    expect(f.stageBoolean.mock.calls[0][0]).toMatchObject({command:{type:"boolean_many",operation:"union",operands:["a","b","c"]}});
  });
  it("repeated same-root second-group clicks cannot duplicate or replace the target",async()=>{
    const f=setup();f.start("BooleanDifference");f.t.pick(hit("a"));await f.t.finish();
    f.t.pick(hit("a"));f.t.pick(hit("b"));f.t.pick(hit("b"));await f.t.finish();
    expect(f.stageBoolean.mock.calls[0][0]).toMatchObject({command:{type:"boolean_sets",operation:"difference",targets:["a"],tools:["b"]}});
  });
  it("wrong-type picks never silently change the preceding selected target",async()=>{
    const f=setup();f.start("BooleanDifference");f.t.pick(hit("a"));
    f.t.pickGroup!([hit("curve","curve"),hit("datum","point")],"replace");
    expect(f.ids()).toEqual(["a"]);await f.t.finish();f.t.pick(hit("c"));await f.t.finish();
    expect(f.stageBoolean.mock.calls[0][0]).toMatchObject({command:{type:"boolean_sets",operation:"difference",targets:["a"],tools:["c"]}});
  });
  it("supports cancellation and expired pick document without publishing",async()=>{
    const f=setup();f.start("BooleanUnion");f.t.pick(hit("a"));f.t.pick(hit("b"));f.expire();await f.t.finish();
    expect(f.stageBoolean).not.toHaveBeenCalled();expect(f.t.active()).toBe(false);
    const g=setup();g.start("BooleanSplit");expect(g.t.cancel()).toBe(true);expect(g.t.cancel()).toBe(false);expect(g.stageBoolean).not.toHaveBeenCalled();
  });
  it("rejects malformed inline text and does not consume ordinary Split",()=>{
    const f=setup();expect(f.start("BooleanDifference","left=a")).toBe(true);expect(f.t.active()).toBe(false);
    expect(f.start("Split","")).toBe(false);expect(isOrderedBooleanNameV2("BooleanSplit")).toBe(true);
  });
});

it("mixed command marquees retain only whole operands and leave the confirmed target group frozen",async()=>{
  const f=setup(),guide=hit("construction-line","curve"),datum=hit("survey","point");
  f.start("BooleanDifference");
  f.t.pickGroup!([hit("wall-a"),guide,hit("wall-b"),datum],"replace");
  expect(f.ids()).toEqual(["wall-a","wall-b"]);
  await f.t.finish();
  expect(f.stageBoolean).not.toHaveBeenCalled();
  f.t.pickGroup!([hit("wall-a"),guide,hit("knife-a"),hit("knife-b"),datum],"replace");
  f.t.pickGroup!([guide,hit("wall-b"),hit("knife-a")],"remove");
  f.t.pickGroup!([datum,hit("knife-c")],"add");
  expect(f.ids()).toEqual(["wall-a","wall-b","knife-b","knife-c"]);
  await f.t.finish();
  expect(f.stageBoolean).toHaveBeenCalledOnce();
  expect(f.stageBoolean).toHaveBeenCalledWith(expect.objectContaining({
    command:{type:"boolean_sets",operation:"difference",targets:["wall-a","wall-b"],tools:["knife-b","knife-c"]},
  }));
  expect(f.p.execute).not.toHaveBeenCalled();
});
it("a stale body in a mixed command window does not silently validate a partial operand group",()=>{
  const f=setup();
  f.start("BooleanUnion");
  f.t.pick(hit("a"));
  f.t.pickGroup!([hit("usable"),hit("datum","point"),hit("expired","body",()=>false)],"replace");
  expect(f.ids()).toEqual(["a"]);
  expect(f.stageBoolean).not.toHaveBeenCalled();
});
