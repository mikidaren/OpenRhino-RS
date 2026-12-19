import {subDCurtain} from "./subdCurtain";
import {checkSubDCurtain} from "./checkSubDCurtain";
import {describe,expect,it,vi} from "vitest";
import {createSubDPlaneCage,subdCageToMesh,type SubDCage} from "../../core/geometry/subd";
import {resolveCommandInput,suggestCommands} from "../../rhino/commands";
import type {SubObjectSelection} from "../../types/blueprint";
import {GuardedEdgePick,moveSubDGuarded} from "./moveSubDGuarded";

it("keeps Move first for shared prefixes without hiding the guarded variant", () => {
  for (const prefix of ["mo", "mOv", "Move"]) {
    expect(suggestCommands(prefix, 2).map(s => s.name)).toEqual(["Move", "MoveSubDGuarded"]);
  }
  expect(suggestCommands("MoveSubD", 1)[0]?.name).toBe("MoveSubDGuarded");
  expect(suggestCommands("mov", 1, { MOV: "Copy" })[0]?.name).toBe("Copy");
  expect(suggestCommands("mov", 1, { Move: "Copy" })[0]?.name).toBe("Move");
});

// Four spans across, two deep. The last column (4,9,14) is untouched.
const cage=createSubDPlaneCage(12,8,4,2);
const mesh=subdCageToMesh(cage,"test");
const command="Edge=2:3 Protect=4:9:14 Delta=0,0,450mm";
const run=(raw=command)=>moveSubDGuarded(raw,cage,mesh,"m",false);
it("offers the command and refuses propagated display drift, not just control displacement",()=>{
  const parsed=resolveCommandInput("MoveSubDGuarded "+command)!;
  expect(suggestCommands("MoveSubDG",5).map(x=>x.name)).toContain("MoveSubDGuarded");
  const original=structuredClone({mesh,cage});
  const result=run(parsed.rawArgs);
  expect(result.samples).toBe(9);
  expect(result.max).toBeCloseTo(0.0703125,12);
  expect(result.next).toBeUndefined();
  expect({mesh,cage}).toEqual(original);
});
it("honours a precise threshold, reversed chain, check-only and document units",()=>{
  expect(run(command+" Tolerance=70.31249mm").next).toBeUndefined();
  expect(run(command+" Tolerance=70.3125mm").next).toBeDefined();
  const reversed=command.replace("4:9:14","14:9:4");
  expect(run(reversed).max).toBe(run().max);
  const far=command.replace("2:3","1:2");
  expect(run(far+" CheckOnly=Yes").next).toBeUndefined();
  const result=moveSubDGuarded(far.replace("450mm","450"),cage,mesh,"mm",true);
  expect(result.max).toBe(0);
  expect(result.next!.cage.vertices[1][2]).toBe(0.45);
  expect(result.next!.mesh.id).toBe(mesh.id);
});
it("does not guess bad syntax, skipped or interior edges or stale display",()=>{
  for(const bad of ["",command+" Foo=1",command+" Tolerance=-1",command+" CheckOnly=Maybe",
    command+" Edge=0:1",command.replace("2:3","1:8"),command.replace("4:9:14","3:8:13"),
    command.replace("4:9:14","4:14"),command.replace("4:9:14","4:9:4"),command.replace("450mm","0")])
    expect(()=>run(bad),bad).toThrow();
  const stale=structuredClone(mesh);
  stale.positions[0][2]+=0.1;
  expect(()=>moveSubDGuarded(command,cage,stale,"m",true)).toThrow(/RefreshSubD/);
});

it("expands only an explicit bounded index range and verifies every naked segment",()=>{
  const path="Edge=2:7 Protect=0..4 Delta=0,0,450mm CheckOnly=Yes";
  expect(run(path).samples).toBe(17);
  expect(run(path).max).toBe(run(path.replace("0..4","4:3:2:1:0")).max);
  for(const invalid of ["4..4","0..5","1..1e9","0..99999999"])
    expect(()=>run(path.replace("0..4",invalid))).toThrow();
  for(const raw of [path.replace("2:7","2:9007199254740992"),path.replace("0..4","0:9007199254740992"),
    path.replace("0..4","9007199254740992..9007199254740994"),path.replace("0..4","9007199254740991..9007199254740992")])
    expect(()=>run(raw)).toThrow(/Zero-based/);
  const flat={...cage,smooth:false};
  const stale=subdCageToMesh(flat,"flat");
  stale.edges[0][2]+=0.1;
  expect(()=>moveSubDGuarded(path,flat,stale,"m",false)).toThrow(/RefreshSubD/);
});

describe("guarded displacement through ordered viewport picks",()=>{
  const pick=(a:number,b:number,id=mesh.id):SubObjectSelection=>({
    meshId:id,kind:"edge",controlComponent:{kind:"edge",vertices:[a,b]},
    vertexIndices:[],triangleIndices:[],normal:[0,0,1],centroid:[0,0,0],area:0,
  });
  const delta="Delta=0,0,450mm";
  function begin(raw=delta){
    const submit=vi.fn((args:string)=>moveSubDGuarded(args,cage,mesh,"m",false));
    const session=new GuardedEdgePick(mesh.id,cage,raw,"m",false,submit);
    return {session,submit};
  }
  it("uses the exact scripted displacement test after ordered pointer picks and correction",()=>{
    const {session:s,submit}=begin();
    s.pick(pick(2,3));s.pick(pick(9,4));s.pick(pick(9,14));
    expect(s.items.map(p=>p.chainSeed)).toEqual([true,false,false]);
    s.back();expect(s.items).toHaveLength(2);
    s.pick(pick(14,9));expect(submit).not.toHaveBeenCalled();
    s.accept();
    const result=submit.mock.results[0].value;
    expect(result.max).toBeCloseTo(0.0703125,12);
    expect(result.samples).toBe(9);expect(result.next).toBeUndefined();
    const far=begin();
    for(const e of [pick(1,2),pick(14,9),pick(4,9)]) far.session.pick(e);
    far.session.accept();expect(far.submit.mock.results[0].value.next.cage.vertices[1][2]).toBe(0.45);
  });
  it("never accepts a partial order, wrong owner, repeated segment, branch, interior or unknown edge",()=>{
    for(const bad of [pick(4,9,"other"),pick(4,9),pick(9,8),pick(1,2),pick(20,21),pick(0,5),null]){
      const {session:s,submit}=begin();
      s.pick(pick(1,2));s.pick(pick(4,9));
      expect(()=>s.pick(bad)).toThrow();
      expect(submit).not.toHaveBeenCalled();
    }
    const {session,submit}=begin();session.pick(pick(2,3));
    expect(()=>session.accept()).toThrow();expect(submit).not.toHaveBeenCalled();
    for(const raw of ["","Delta=0,0,0",delta+" CheckOnly=maybe",delta+" Edge=1:2"]) expect(()=>begin(raw)).toThrow();
  });
});

describe("SubD curtain diagnostics use current control cages",()=>{
  const input=(id:string,cage:SubDCage)=>({mesh:subdCageToMesh(cage,id),cage});
  const roof=createSubDPlaneCage(32,18,16,2,[0,0,8]);
  const picks=Array.from({length:16},(_,i)=>({meshId:"roof",controlComponent:{kind:"edge" as const,vertices:[i,i+1] as [number,number]}}));
  const build=(source:SubDCage)=>input("wall",subDCurtain("BaseZ=0.08m",picks,source).cage);
  const source=input("roof",roof), wall=build(roof);
  it("checks the old head by station in either selection order without changing either owner",()=>{
    expect(resolveCommandInput("CheckSubDCurtain")?.spec.category).toBe("SubD");
    expect(checkSubDCurtain([wall,source],false)).toMatchObject({max:0,count:64,panels:[]});
    const moved=structuredClone(roof);
    for(const i of [14,15]) moved.vertices[i][2]+=0.45;
    const current=input("roof",moved), before=structuredClone([wall,current]);
    const result=checkSubDCurtain([current,wall],false);
    expect(result).toEqual(checkSubDCurtain([wall,current],true));
    expect(result.max).toBeCloseTo(0.4359375,12);
    expect(result.panels).toEqual(Array.from({length:15},(_,i)=>i+1));
    expect(checkSubDCurtain([current,build(moved)],false).max).toBe(0);
    expect([wall,current]).toEqual(before);
  });
  it("does not guess changed XY, duplicate projected paths, stale displays or non-panel targets",()=>{
    const altered=structuredClone(roof); altered.vertices[8][0]+=0.01;
    const twin=structuredClone(roof);
    twin.faces.push(...roof.faces.map(f=>f.map(i=>i+roof.vertices.length)));
    twin.vertices.push(...roof.vertices.map(([x,y,z]):[number,number,number]=>[x,y,z+2]));
    const stale=structuredClone(wall); stale.mesh.positions[0][2]+=0.2;
    for(const pair of [[input("roof",altered),wall],[input("roof",twin),wall],[source,stale],
      [source,source],[source],[wall,wall],[source,wall,wall],[source,input("other",roof)]])
      expect(()=>checkSubDCurtain(pair,false)).toThrow();
  });
});
