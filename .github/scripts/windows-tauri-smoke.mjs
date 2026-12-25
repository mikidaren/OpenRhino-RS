/** Tests an already-installed TOMO3D on its actual Windows desktop. No server, CDP, test API or dependency installation. */
import {spawnSync} from 'node:child_process';
import {readFileSync as read,writeFileSync as write,mkdirSync,existsSync,statSync} from 'node:fs';
import {join,isAbsolute} from 'node:path';import {fileURLToPath} from 'node:url';
import {parseArgs} from 'node:util';import {createHash} from 'node:crypto';import assert from 'node:assert/strict';
const {values:a}=parseArgs({options:Object.fromEntries(['exe','evidence','version','commit'].map(k=>[k,{type:'string'}]))});
assert.equal(process.platform,'win32');assert(isAbsolute(a.exe)&&statSync(a.exe).isFile()&&isAbsolute(a.evidence)&&/^(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)(?:-(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*))*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/.test(a.version)&&/^[a-f0-9]{40}$/.test(a.commit));
assert.equal(process.env.GITHUB_SHA,a.commit);mkdirSync(a.evidence,{recursive:true});
const hash=b=>createHash('sha256').update(b).digest('hex');
const out=join(a.evidence,'smoke.json');assert(!existsSync(out));
const R={commit:a.commit,version:a.version,installedExe:a.exe,installedSHA256:hash(read(a.exe)),attempt:process.env.GITHUB_RUN_ATTEMPT,run:process.env.GITHUB_RUN_ID,status:'incomplete'};
function native(name){
 const path=join(a.evidence,name);assert(statSync(path).size<=16*1024*1024);
 const bytes=read(path),doc=JSON.parse(bytes.toString('utf8').replace(/^\uFEFF/,''));assert.equal(doc.schemaVersion,'tomo3d.project.kernel-session/2');assert.equal(doc.kernelRevision,1);
 const cp=JSON.parse(doc.kernelCheckpoint);assert.equal(cp.schema,'tomo.session-history/1');assert.equal(cp.revision,1);assert.equal(cp.cursor,1);assert.equal(cp.current.length,1);
 const row=cp.snapshots[cp.current[0]];assert.equal(row.kind,'body');const body=JSON.parse(row.archive);
 assert.equal(body.schema,'tomo.brep/2');assert(body.id);assert.equal(body.shells.length,1);assert.equal(body.shells[0].kind,'outer');assert.equal(body.faces.length,6);assert.equal(body.edges.length,12);assert.equal(body.vertices.length,8);
 const axes=['x','y','z'].map(k=>[...new Set(body.vertices.map(v=>v.position[k]))].sort((a,b)=>a-b));assert.deepEqual(axes.map(v=>v.length),[2,2,2]);assert.deepEqual(axes.map(v=>v[1]-v[0]),[4,3,2]);assert.equal(new Set(body.vertices.map(v=>JSON.stringify(v.position))).size,8);
 return {bytes:bytes.length,sha256:hash(bytes),checkpoint:hash(doc.kernelCheckpoint),brep:hash(row.archive),id:body.id,dimensions:[4,3,2],revision:1};
}
try{
 const script=fileURLToPath(new URL('./windows-tauri-smoke-ui.ps1',import.meta.url));
 const run=spawnSync('powershell.exe',['-NoProfile','-NonInteractive','-STA','-File',script,'-Exe',a.exe,'-Evidence',a.evidence,'-Version',a.version],{encoding:'utf8',timeout:270000,windowsHide:false});
 write(join(a.evidence,'desktop-stdout.log'),run.stdout||'');write(join(a.evidence,'desktop-stderr.log'),run.stderr||'');if(run.error)throw run.error;
 assert.equal(run.status,0,run.stderr?.slice(-1600));const pid=JSON.parse(read(join(a.evidence,'sessions.json'),'utf8').replace(/^\uFEFF/,''));
 assert.equal(pid.length,2);assert(pid[0].pid!==pid[1].pid&&pid.every(p=>p.hwnd&&p.closed));R.windows=pid;
 R.first=native('created.tomo');R.reopened=native('reopened.tomo');for(const k of ['id','brep','revision','checkpoint'])assert.deepEqual(R.first[k],R.reopened[k],k);
 R.status='passed';
}catch(e){R.error=String(e.message);process.exitCode=1;}finally{write(out,JSON.stringify(R,null,2));console.log(JSON.stringify(R));}
