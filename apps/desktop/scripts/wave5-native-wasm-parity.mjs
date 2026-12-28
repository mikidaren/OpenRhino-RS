// Replay actual native registry stdout (WAVE5_WIRE / CURVATURE_WIRE) through
// the generated browser kernel. Authoritative receipts/checkpoints are exact;
// only derived display numbers admit binary64 rounding at the final place.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
import assert from 'node:assert/strict';
const [log, dir = 'src/api/generated'] = process.argv.slice(2);
assert(log, 'Usage: node scripts/wave5-native-wasm-parity.mjs native-wire.log [generated-dir]');
const rows=readFileSync(log,'utf8').split(/\r?\n/).flatMap(line=>{
  const m=line.match(/(?:^|\s)(?:WAVE5_WIRE|CURVATURE_WIRE) (\[.*\])$/);return m?[JSON.parse(m[1])]:[];
});
assert(rows.length>0,'No actual native wire rows');
const module=await import(pathToFileURL(resolve(dir,'prism.js')).href);
await module.default({module_or_path:readFileSync(resolve(dir,'prism_bg.wasm'))});
let exact=0,derivedRoundoff=0,maxAbsolute=0;
function compare(native,wasm,path=[]){
  if(Object.is(native,wasm)||native===wasm)return;
  const derived=path.includes('display')||path.includes('principal');
  if(derived&&typeof native==='number'&&typeof wasm==='number'){
    const delta=Math.abs(native-wasm);maxAbsolute=Math.max(maxAbsolute,delta);
    assert(delta<=16*Number.EPSILON*Math.max(1,Math.abs(native),Math.abs(wasm)),`Display divergence ${path.join('.')} ${native} vs ${wasm}`);return;
  }
  assert(native!==null&&wasm!==null&&typeof native==='object'&&typeof wasm==='object',`Native/WASM divergence at ${path.join('.')}: ${JSON.stringify(native)} vs ${JSON.stringify(wasm)}`);
  assert.deepEqual(Object.keys(native).sort(),Object.keys(wasm).sort(),`Structure at ${path.join('.')}`);
  for(const key of Object.keys(native))compare(native[key],wasm[key],[...path,key]);
}
for(const [input,raw] of rows){
  const actual=module.session_command_v2(input);
  if(actual===raw){exact++;continue;}
  try{compare(JSON.parse(raw),JSON.parse(actual));derivedRoundoff++;}catch(e){console.error('Request:',input);throw e;}
}
console.log(JSON.stringify({requests:rows.length,byteExact:exact,equivalentWithDerivedRoundoff:derivedRoundoff,maxAbsolute},null,2));
