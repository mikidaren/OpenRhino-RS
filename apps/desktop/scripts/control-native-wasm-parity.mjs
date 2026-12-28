// Replay actual native control-lattice/edit requests through the generated
// Rust WASM. Durable geometry/checkpoints must match byte-for-byte; only
// evaluated Greville points and display samples may differ by binary64 roundoff.
import {readFileSync} from "node:fs";
import {pathToFileURL} from "node:url";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const [log,dir="src/api/generated"]=process.argv.slice(2);
assert(log,"Usage: node scripts/control-native-wasm-parity.mjs native-wire.log [generated-dir]");
const rows=readFileSync(log,"utf8").split(/\r?\n/).flatMap(line=>{
  const match=line.match(/(?:^|\s)CONTROL_WIRE (\[.*\])$/);
  return match?[JSON.parse(match[1])]:[];
});
assert(rows.length>0,"No actual native wire rows");
const module=await import(pathToFileURL(resolve(dir,"prism.js")).href);
await module.default({module_or_path:readFileSync(resolve(dir,"prism_bg.wasm"))});
let exact=0,derivedRoundoff=0,maxAbsolute=0;
function compare(a,b,path=[]){
  if(Object.is(a,b)||a===b)return;
  if((path.includes("greville")||path.includes("display"))&&typeof a==="number"&&typeof b==="number"){
    const delta=Math.abs(a-b);maxAbsolute=Math.max(maxAbsolute,delta);
    assert(delta<=32*Number.EPSILON*Math.max(1,Math.abs(a),Math.abs(b)),`Derived divergence ${path.join(".")}: ${a} / ${b}`);
    return;
  }
  assert(a!==null&&b!==null&&typeof a==="object"&&typeof b==="object",`Native/WASM divergence ${path.join(".")}: ${JSON.stringify(a)} / ${JSON.stringify(b)}`);
  assert.deepEqual(Object.keys(a).sort(),Object.keys(b).sort(),`Structure ${path.join(".")}`);
  for(const key of Object.keys(a))compare(a[key],b[key],[...path,key]);
}
for(const [input,expected] of rows){
  const actual=module.session_command_v2(input);
  if(actual===expected){exact++;continue;}
  try{compare(JSON.parse(expected),JSON.parse(actual));derivedRoundoff++;}catch(error){console.error("Request:",input);throw error;}
}
console.log(JSON.stringify({requests:rows.length,byteExact:exact,equivalentWithDerivedRoundoff:derivedRoundoff,maxAbsolute},null,2));
