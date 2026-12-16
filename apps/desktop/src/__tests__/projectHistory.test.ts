import { expect, it } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { makeBox } from "../core/geometry/meshBuilders";

const meshes = ["a","b","c"].map(id => ({...makeBox(2,1,3,{x:0,y:0,z:0}),id}));
const historyLinks: [string,string][] = [["b","a"],["c","b"]];
const raw = (links:unknown) => JSON.stringify({...JSON.parse(serializeTomo3DProjectStrict({meshes})),historyLinks:links});

it("keeps only formal child-parent pairs on save and reopen",()=>{
  const saved = serializeTomo3DProjectStrict({meshes, historyLinks:[...historyLinks,["preview","a"],["a","expired"]]});
  const r = deserializeTomo3DProject(saved);
  if (!r.ok) throw Error(r.error);
  expect(r.project.historyLinks).toEqual(historyLinks);
  expect(JSON.parse(serializeTomo3DProjectStrict({meshes})).historyLinks).toBeUndefined();
});
it("rejects malformed, orphan, duplicate, cyclic and ambiguous references before changing documents",()=>{
  for (const links of [null,{},[["b"]],[["b","x"]],[["b","a"],["b","c"]],[["a","a"]],[...historyLinks,["a","c"]]]) {
    expect(deserializeTomo3DProject(raw(links)).ok,JSON.stringify(links)).toBe(false);
  }
  expect(()=>serializeTomo3DProjectStrict({meshes,historyLinks,curves:[{id:"a",points:[{x:0,y:0,z:0},{x:1,y:1,z:0}],closed:false,kind:"Line"}]})).toThrow(/Ambiguous history endpoint/);
});
