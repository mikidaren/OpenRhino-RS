import {expect,it} from "vitest";
import {createSubDPlaneCage,subdCageToMesh} from "../../core/geometry/subd";
import {resolveCommandInput,suggestCommands} from "../../rhino/commands";
import {moveSubDGuarded} from "./moveSubDGuarded";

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
