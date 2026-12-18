import assert from "node:assert/strict";
import {it} from "vitest";
import {checkExactProjectKeys,decodeExactJsonLiteral} from "./exactProjectKeys";

it("rejects top-level duplicate keys instead of selecting the last body",()=>{
  assert.deepEqual(decodeExactJsonLiteral('{"bodyId":"first","bodyId":"last"}'),{kind:"rejected",code:"duplicate-key"});
});

it("rejects escaped-equivalent keys in nested array objects",()=>{
  assert.deepEqual(decodeExactJsonLiteral(String.raw`{"outer":[{"start":[0,0],"sta\u0072t":[4,0]}]}`),{kind:"rejected",code:"duplicate-key"});
  assert.deepEqual(decodeExactJsonLiteral(String.raw`{"frame":{"🚧":1,"\ud83d\udea7":2}}`),{kind:"rejected",code:"duplicate-key"});
});

it("treats string content as one token and permits repeated keys in different objects",()=>{
  const raw=JSON.stringify({note:'{"bodyId": "fake", "bodyId": "fake"}',outer:[{start:[1,0]},{start:[2,0]}]});
  assert.deepEqual(decodeExactJsonLiteral(raw),{kind:"ready",value:JSON.parse(raw)});
  assert.deepEqual(decodeExactJsonLiteral('{"__proto__":1,"frame":{"__proto__":2}}'),{
    kind:"ready",value:JSON.parse('{"__proto__":1,"frame":{"__proto__":2}}'),
  });
});

it("reports malformed or non-object input without binding it",()=>{
  for(const raw of ['{"bodyId":"bad",}','{"x":1} not-json','{"x":"bad\\q"}','[]','true','null',''])
    assert.deepEqual(decodeExactJsonLiteral(raw),{kind:"rejected",code:"invalid-json"});
});

it("limits UTF-8 bytes and nested scopes",()=>{
  for(const raw of [JSON.stringify({p:"x".repeat(262_144)}),JSON.stringify({p:"界".repeat(100_000)}),
    '{"p":'+'['.repeat(32)+'0'+']'.repeat(32)+'}'])
    assert.deepEqual(decodeExactJsonLiteral(raw),{kind:"rejected",code:"input-limit"});
});

it("keeps archive metadata permissive while guarding its authority fields",()=>{
  assert.doesNotThrow(()=>checkExactProjectKeys('{"extras":{"id":1,"id":2}}'));
  assert.throws(()=>checkExactProjectKeys('{"exactBodies":[{"id":1,"id":2}]}'),/Duplicate key in exact project/);
  assert.throws(()=>checkExactProjectKeys('{"schemaVersion":1,"schemaVersion":2}'),/Duplicate key in exact project/);
  assert.throws(()=>checkExactProjectKeys('{"extras":'+'['.repeat(128)+'0'+']'.repeat(128)+'}'),/Exact project exceeds nesting depth 128/);
});
