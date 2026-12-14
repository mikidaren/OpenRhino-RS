import { expect, it } from "vitest";
import { createOpenGate, readOpenFile } from "./projectOpen";

const state = () => ({ session: {}, revision: 0, graph: {} });
const file = (name:string, value:string) => ({ name, text:async () => value });

it("newer invalid choice still revokes a blocked earlier read and late read failures", async () => {
  const begin = createOpenGate(stateOnce());
  const old = begin();
  let fail!: () => void;
  const blocked = readOpenFile(old, {name:"old.openrhino.json", text:() =>
    new Promise<string>((_,reject) => { fail = () => reject(new Error("late failure")); })});
  const latest = begin();
  const invalid = await readOpenFile(latest,file("bad.openrhino.json",'{"schemaVersion":999}'),true);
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
    app: "OpenRhino-RS", schemaVersion: 4, exactBodies: [], asset: { version: "2.0" },
  });
  const result = await readOpenFile(begin(), file("renamed.json", renamed), true);
  expect(result).toMatchObject({ kind: "error", message: expect.stringMatching(/schemaVersion/) });
  const gltf = await readOpenFile(begin(), file("mesh.json", '{"asset":{"version":"2.0"}}'), true);
  expect(gltf).toEqual({ kind: "cad" });
});
