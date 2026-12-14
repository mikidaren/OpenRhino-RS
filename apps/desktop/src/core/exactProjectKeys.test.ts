import { expect, it } from "vitest";
import { makeBox } from "./geometry/meshBuilders";
import { deserializeOpenRhinoProject as read, serializeOpenRhinoProjectStrict as save } from "./projectIO";
import type { CanonicalBody } from "../api/canonicalKernel";

const mesh = (id: string) => ({ ...makeBox(1,2,3,{x:0,y:0,z:1.5}), id });
const graph = { format:"tomo.brep/1", shell:{id:"a"} } as CanonicalBody;
const v5 = JSON.parse(save({meshes:[mesh("a")], canonicalBodies:[graph]}));
const { canonicalBodies, ...rest } = v5;

it("rejects conflicting authority keys in either order, including escaped spellings", () => {
  const first = JSON.stringify(canonicalBodies);
  const other = JSON.stringify([{...graph,shell:{id:"b"}}]);
  for (const [a,b] of [[first,other],[other,first]]) {
    const raw = JSON.stringify(rest).slice(0,-1) + ',"canonicalBodies":'+a+',"canonicalBod\\u0069es":'+b+'}';
    expect(read(raw)).toMatchObject({ok:false,error:expect.stringContaining("Duplicate")});
  }
  expect(read('{"schemaVersion":2,'+JSON.stringify(v5).slice(1)).ok).toBe(false);
});

it("checks nested graph keys without confusing quoted text, siblings or array members", () => {
  const text = String.raw`"}], "shell": "id": \\ \" : "canonicalBodies"`;
  const raw = JSON.stringify({...v5,canonicalBodies:[{...graph, notes:[{text},{text}]}]},null,2);
  expect(read(raw).ok).toBe(true);
  expect(read(raw.replace('"shell": {', '"shell": {"i\\u0064":"b",')).ok).toBe(false);
  const deep = raw.replace('"notes":', '"deep":'+'['.repeat(150)+'0'+']'.repeat(150)+',"notes":');
  expect(read(deep)).toMatchObject({ok:false,error:expect.stringContaining("depth")});
});

it("checks nested exactBodies in schema 3 and 4 but leaves normal v2 on its existing path", () => {
  for (const ids of [["a"],["a","b"]]) {
    const exactBodies = ids.map(shellId=>({version:1 as const,unit:"m" as const,body:{shellId,solid:{opaque:true}}}));
    const raw = JSON.stringify(JSON.parse(save({meshes:ids.map(mesh),exactBodies})));
    expect(read(raw).ok).toBe(true);
    expect(read(raw.replace('"opaque":true','"opaque":false,"opaque":true')).ok).toBe(false);
  }
  expect(read('{"schemaVersion":2,'+JSON.stringify({...rest,schemaVersion:2}).slice(1)).ok).toBe(true);
});
