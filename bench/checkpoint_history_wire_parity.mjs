import {readFileSync} from 'node:fs';
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
const [log,dir]=process.argv.slice(2);
const rows=readFileSync(log,'utf8').split(/\r?\n/).flatMap(line=>{const m=line.match(/(?:^|\s)BLOCK_ATOMIC_WITNESS (\[.*\])$/);return m?[JSON.parse(m[1])]:[]});
if(!rows.length)throw Error('no actual native wire rows');
const wasm=await import(pathToFileURL(resolve(dir,'prism.js')).href);
await wasm.default({module_or_path:readFileSync(resolve(dir,'prism_bg.wasm'))});
for(let i=0;i<rows.length;i++){const [input,expected]=rows[i];const actual=wasm.session_command_v2(input);if(actual!==expected){let n=0;while(n<Math.min(actual.length,expected.length)&&actual[n]===expected[n])n++;throw Error('wire row '+i+' divergence at byte '+n+': '+actual.slice(n,n+180)+' vs '+expected.slice(n,n+180));}}
console.log(JSON.stringify({rows:rows.length,byteExact:rows.length}));
