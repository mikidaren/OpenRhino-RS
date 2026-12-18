// Reproducible exact Line cold-open fixture; no direct model-state writes.
import assert from "node:assert/strict";
import {mkdir,readFile,writeFile} from "node:fs/promises";
import {resolve,join} from "node:path";
import {pathToFileURL} from "node:url";
import {createHash} from "node:crypto";

const [gluePath,wasmPath,templatePath,out,wasmSha,displayState]=process.argv.slice(2);
assert(gluePath&&wasmPath&&templatePath&&out&&/^[a-f0-9]{64}$/.test(wasmSha??"")&&["ready","old"].includes(displayState),
 "Usage: node line-seed.mjs PRISM.js PRISM_BG.wasm CAP_SEED.tomo3d.json OUT WASM_SHA256 ready|old");
const sha=b=>createHash("sha256").update(b).digest("hex");
const wasm=await readFile(wasmPath),templateBytes=await readFile(templatePath);
assert.equal(sha(wasm),wasmSha);
assert.equal(sha(templateBytes),"e759322da3c81abcf4082ec77ea8ad651ee6c271577a15cb1308cff0e88465f9");
const container=JSON.parse(templateBytes);
assert.equal(container.schemaVersion,"tomo3d.project.kernel-session/2");
assert.deepEqual(container.projectMetadata.meshes,[]);
assert.deepEqual(container.projectMetadata.curves,[]);
const glue=await import(pathToFileURL(resolve(gluePath)).href);
await glue.default({module_or_path:wasm});
const source="line-fixture-author",cold="line-fixture-cold",id="exact-line-fixture";
function rpc(documentId,op,rev,rest={}){
 const response=JSON.parse(glue.session_command_v2(JSON.stringify({protocolVersion:2,documentId,op,...rest})));
 assert.equal(response.documentId,documentId);
 assert.equal(response.ok,true,JSON.stringify(response));
 assert.equal(response.revision,rev);
 return response.result;
}
const read=(doc,rev)=>rpc(doc,"read",rev,{expectedRevision:rev,chordTolerance:0.001});
const command={type:"line",id,start:{x:-5,y:0,z:0},end:{x:5,y:0,z:0}};
rpc(source,"open",0);
rpc(source,"execute",1,{expectedRevision:0,command});
const archive=rpc(source,"checkpoint",1,{expectedRevision:1}).archive;
const journal=JSON.parse(archive);
assert.equal(journal.schema,"tomo.session-replay/1");
assert.equal(journal.revision,1);
assert.equal(journal.entries.length,1);
assert.deepEqual(JSON.parse(journal.entries[0].command),command);
const observed=read(source,1);
assert.equal(observed.views.length,1);
assert.equal(observed.undoDepth,1);
const view=observed.views[0];
assert.equal(view.entityId,id);
assert.equal(view.display.kind,"curve");
if(displayState==="ready"){
 assert.equal(view.display.status,"ready");
 assert.equal(view.display.representation,"line");
 assert.deepEqual(view.display.placement.origin,command.start);
 assert.deepEqual(view.display.positions,[[0,0,0],[10,0,0]]);
}else{
 assert.equal(view.display.status,"unavailable");
 assert.equal(view.display.code,"curveDisplayUnsupported");
}
rpc(cold,"stage_open",1,{archive});
assert.deepEqual(read(cold,1),observed);
assert.equal(rpc(cold,"checkpoint",1,{expectedRevision:1}).archive,archive);
rpc(cold,"execute",2,{expectedRevision:1,command:{type:"undo"}});
const undone=read(cold,2);
assert.deepEqual(undone.views,[]);
assert.equal(undone.undoDepth,0);
assert.equal(undone.redoDepth,1);
const text=JSON.stringify({...container,projectMetadata:{...container.projectMetadata,name:"exact-line-fixture"},kernelRevision:1,kernelCheckpoint:archive})+"\n";
const evidence={fixtureOnly:true,stockUiNotRun:true,entityId:id,fixtureSha256:sha(text),wasmSha256:wasmSha,displayState:view.display.status,command,coldReopenVerified:true,undoVerified:true};
await mkdir(out,{recursive:true});
await writeFile(join(out,"exact-line-fixture.tomo3d.json"),text);
await writeFile(join(out,"exact-line-fixture.proof.json"),JSON.stringify(evidence,null,2)+"\n");
console.log(JSON.stringify(evidence));
