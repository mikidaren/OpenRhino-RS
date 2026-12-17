import { expect, it } from "vitest";
import { createOpenGate, readOpenFile } from "./projectOpen";

const state = () => ({ session: {}, revision: 0, graph: {} });
const file = (name:string, value:string) => ({ name, text:async () => value });

it("newer invalid choice still revokes a blocked earlier read and late read failures", async () => {
  const begin = createOpenGate(stateOnce());
  const old = begin();
  let fail!: () => void;
  const blocked = readOpenFile(old, {name:"old.tomo3d.json", text:() =>
    new Promise<string>((_,reject) => { fail = () => reject(new Error("late failure")); })});
  const latest = begin();
  const invalid = await readOpenFile(latest,file("bad.tomo3d.json",'{"schemaVersion":999}'),true);
  expect(invalid).toMatchObject({kind:"error"});
  fail();
  expect(await blocked).toEqual({kind:"superseded"});
  expect(old.current()).toBe(false);
  expect(latest.current()).toBe(true);
});

function stateOnce() {
  const snapshot = state();
  return () => snapshot;
}

it("rechecks ownership after parsing, including a pending exact kernel restore", () => {
  let doc = state();
  const begin = createOpenGate(() => doc);
  for (const changed of [{revision:1},{session:{}},{graph:{}}]) {
    const ticket = begin();
    expect(ticket.unchanged()).toBe(true);
    doc = {...doc, ...changed};
    expect(ticket.unchanged()).toBe(false);
    expect(ticket.current()).toBe(true);
  }
  const first = begin();
  begin();
  expect(first.current()).toBe(false);
  expect(first.unchanged()).toBe(false);
});

it("only a current shared plain JSON probe can fall back to CAD", async () => {
  const begin = createOpenGate(stateOnce());
  expect(await readOpenFile(begin(), file("scene.json","{}"), true)).toEqual({kind:"cad"});
  expect(await readOpenFile(begin(), file("scene.json","{}"))).toMatchObject({kind:"error"});
  for (const extension of ["openrhino","tomo3d","blueprint"]) {
    expect(await readOpenFile(begin(),file("broken."+extension+".json","{"),true)).toMatchObject({kind:"error"});
  }
});

it("does not route a renamed exact project to the CAD importer on decode failure", async () => {
  const begin = createOpenGate(stateOnce());
  const renamed = JSON.stringify({
    app: "TOMO3D", schemaVersion: 4, exactBodies: [], asset: { version: "2.0" },
  });
  const result = await readOpenFile(begin(), file("renamed.json", renamed), true);
  expect(result).toMatchObject({ kind: "error", message: expect.stringMatching(/schemaVersion/) });
  const gltf = await readOpenFile(begin(), file("mesh.json", '{"asset":{"version":"2.0"}}'), true);
  expect(gltf).toEqual({ kind: "cad" });
});

it.each([0,-2])("keeps V7 height %s tagged with its recovered owner instead of a legacy projection",async height=>{
  const {rectangleProjectFixture}=await import("./sketchRectangleProjectFixture");
  const {text,owners}=rectangleProjectFixture(height);
  const begin=createOpenGate(stateOnce());
  expect(await readOpenFile(begin(),file("owned.tomo3d.json",text),true)).toMatchObject({
    kind:"project",payload:{kind:"rectangle",owners,project:{meshes:[{id:"unrelated-box"},{id:"native-sheet"}]}},
  });
});
it("never routes escaped, duplicate or unsupported rectangle authority to CAD or legacy",async()=>{
  const begin=createOpenGate(stateOnce());
  const {rectangleProjectFixture}=await import("./sketchRectangleProjectFixture");
  const archive=JSON.parse(rectangleProjectFixture().text);
  delete archive.app;
  const malformed=[
    JSON.stringify({...archive,schemaVersion:2}).replace('"sketchRectangleOwners"','"\\u0073ketchRectangleOwners"'),
    JSON.stringify({...archive,schemaVersion:999}),
    '{"schemaVersion":7,"schemaVersion":2,"meshes":[]}',
    '{"\\u0073chemaVersion":70e-1,"schemaVersion":2,"meshes":[]}',
    '{"ownedRectangleStyles":[],"ownedRectangleStyles":null,"schemaVersion":2,"meshes":[]}',
  ];
  for(const raw of malformed) expect(await readOpenFile(begin(),file("renamed.json",raw),true),raw.slice(0,45))
    .toMatchObject({kind:"error"});
});
it("preserves clean legacy 2 and 6 plus marker-looking text inside a nested payload",async()=>{
  const {ordinaryProjectFixture,retainedProjectFixture}=await import("./sketchRectangleProjectFixture");
  const begin=createOpenGate(stateOnce());
  for(const raw of [ordinaryProjectFixture(),retainedProjectFixture()]) {
    const wire=JSON.parse(raw);
    wire.name='Not an owner: "schemaVersion":7; "sketchRectangleOwners"';
    expect(await readOpenFile(begin(),file("legacy.json",JSON.stringify(wire)),true)).toMatchObject({
      kind:"project",payload:{kind:"legacy",project:{schemaVersion:wire.schemaVersion,name:wire.name}},
    });
  }
});

it("rejects an escaped string version hidden by a later numeric V2 on an otherwise readable legacy project",async()=>{
  const {ordinaryProjectFixture}=await import("./sketchRectangleProjectFixture");
  const raw=ordinaryProjectFixture();
  const begin=createOpenGate(stateOnce());
  expect(await readOpenFile(begin(),file("legacy.json",raw),true)).toMatchObject({kind:"project",payload:{kind:"legacy"}});
  for(const marker of ['"\\u0037"','" \\u0037 "','7e0','"0x7"']) {
    const disguised=raw.replace('"schemaVersion": 2','"schemaVersion":'+marker+',"schemaVersion":2');
    expect(await readOpenFile(begin(),file("disguised.json",disguised),true),marker).toMatchObject({
      kind:"error",message:expect.stringMatching(/duplicate/i),
    });
  }
});

it("keeps a renamed unsupported legacy project out of the CAD fallback", async () => {
  const ticket = createOpenGate(stateOnce())();
  const legacy = JSON.stringify({ schemaVersion: 900, app: "OpenRhino-RS" });
  expect(await readOpenFile(ticket, file("model.json", legacy), true)).toMatchObject({ kind: "error" });
});

it("keeps a truncated renamed mixed project out of both publication routes",async()=>{
  const live=state();
  const begin=createOpenGate(()=>live);
  for(const raw of [
    '{"schemaVersion":9,"meshes":[',
    '{"\\u0073chemaVersion":9e0,"meshes":[',
    '{"canonicalBodies":[',
    '{"\\u0063anonicalDisplayIds":[',
  ]){
    const ticket=begin();
    const result=await readOpenFile(ticket,file("renamed.json",raw),true);
    expect(result,raw).toMatchObject({kind:"error",message:expect.stringMatching(/Invalid JSON/)});
    expect(ticket.unchanged()).toBe(true);
    expect(live.revision).toBe(0);
  }
});

it("does not infer mixed project authority from nested glTF extras or text",async()=>{
  const begin=createOpenGate(stateOnce());
  const asset={version:"2.0",extras:{schemaVersion:9,canonicalBodies:["drawing metadata"],
    canonicalDisplayIds:"unrelated",name:'"schemaVersion":9, "canonicalBodies"'}};
  const gltf=JSON.stringify({asset});
  for(const raw of [gltf,gltf.slice(0,-2),'{"schemaVersion":90,"asset":{',
    '{"asset":[},"schemaVersion":9,','["canonicalBodies","schemaVersion"]']){
    expect(await readOpenFile(begin(),file("drawing.json",raw),true),raw).toEqual({kind:"cad"});
  }
});
import { rustProjectProtected } from "./projectOpen";

it("keeps a no-body Rust redo lane, unacknowledged write and stale Open intent distinct from a fresh bootstrap",()=>{
  let doc={...state(),rustRevision:undefined as object|undefined,rustLocked:false};
  const begin=createOpenGate(()=>doc);
  const before=begin();
  expect(rustProjectProtected({revision:0},null)).toBe(false);
  expect(rustProjectProtected(undefined,{ownsHistory:()=>true})).toBe(true);
  doc={...doc,rustLocked:true};
  expect(before.unchanged()).toBe(false);
  const inflight=begin();
  const undoView={revision:2,caches:[]};
  expect(rustProjectProtected(undoView,{ownsHistory:()=>false})).toBe(true);
  doc={...doc,rustRevision:undoView};
  expect(inflight.unchanged()).toBe(false);
  const atUndo=begin();
  doc={...doc,rustRevision:{revision:3,caches:[]}};
  expect(atUndo.current()).toBe(true);
  expect(atUndo.unchanged()).toBe(false);
});
