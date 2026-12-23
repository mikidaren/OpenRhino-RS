/* Actual wasm-bindgen module, same public native seed and edit JSON. */
const fs=require("fs"),path=require("path"),assert=require("assert/strict");
const [modulePath,seedPath,editPath,out]=process.argv.slice(2);
const w=require(modulePath);
const archive=fs.readFileSync(seedPath,"utf8"),command=JSON.parse(fs.readFileSync(editPath,"utf8"));
let rev=Number(JSON.parse(archive).revision);
const rpc=(op,fields={},ok=true)=>{
 const q={protocolVersion:2,documentId:"public-repeat-parity",op,...fields};
 if(op!=="stage_open")q.expectedRevision=rev;
 const result=JSON.parse(w.session_command_v2(JSON.stringify(q)));
 assert.equal(result.ok,ok,JSON.stringify(result).slice(0,300));
 if(ok)rev=result.revision;
 return result;
};
rpc("stage_open",{archive});
assert.equal(rpc("checkpoint").result.archive,archive);
rpc("execute",{command});
const edited=rpc("checkpoint").result.archive;
fs.writeFileSync(path.join(out,"wasm-edited.json"),edited);
const refusal=rpc("execute",{command},false); // stale expected pitch
assert.match(JSON.stringify(refusal),/stale or nonuniform ordered station pitch/);
assert.equal(rpc("checkpoint").result.archive,edited);
rpc("execute",{command:{type:"undo"}});
fs.writeFileSync(path.join(out,"wasm-undo.json"),rpc("checkpoint").result.archive);
rpc("execute",{command:{type:"redo"}});
fs.writeFileSync(path.join(out,"wasm-redo.json"),rpc("checkpoint").result.archive);
