// Replay original Chromium protocol requests against the same compiled Rust
// WASM in Node; compare the complete decoded reply, then probe checkpoint
// from the committed native registry. This is not a Tauri/native GUI claim.
import fs from "node:fs";
import assert from "node:assert/strict";
import {initSync,session_command_v2} from "../src/api/generated/prism.js";

const traces=process.argv.slice(2);
assert(traces.length>0,"pass one or more actual-rpc.json traces");
initSync({module:fs.readFileSync(new URL("../src/api/generated/prism_bg.wasm",import.meta.url))});
let calls=0,checkpoints=0;
for(const path of traces){
  const cases=JSON.parse(fs.readFileSync(path,"utf8"));
  assert(cases.length>0);
  for(const row of cases){
    let boxes=0;
    for(const {request,reply} of row.calls){
      const raw=session_command_v2(JSON.stringify(request)),actual=JSON.parse(raw);
      assert.deepEqual(actual,reply,`WASM mismatch ${row.case} ${request.op}/${request.command?.type??""}`);
      if(request.op==="execute"&&actual.ok&&["box","box_mm"].includes(request.command?.type)){
        boxes++;
        const q={protocolVersion:2,op:"checkpoint",documentId:request.documentId,expectedRevision:actual.revision};
        const cp=JSON.parse(session_command_v2(JSON.stringify(q)));
        assert(cp.ok,cp);
        const archive=JSON.parse(cp.result.archive);
        assert.equal(archive.revision,actual.revision);
        const cmd=request.command;
        const body=archive.current.map(i=>archive.snapshots[i]).filter(x=>x.kind==="body")
          .map(x=>JSON.parse(x.archive)).find(x=>x.id===cmd.id);
        assert(body,"native checkpoint missing live exact body identity");
        assert.equal(body.schema,"tomo.brep/2");
        assert.equal(body.vertices.length,8);assert.equal(body.edges.length,12);assert.equal(body.faces.length,6);
        assert.equal(body.shells.length,1);assert.equal(body.shells[0].faces.length,6);
        const expected=cmd.type==="box"?[cmd.width,cmd.depth,cmd.height]:cmd.size_mm.map(x=>x/1000);
        for(const [i,key] of ["x","y","z"].entries()){
          const values=body.vertices.map(v=>v.position[key]),lo=Math.min(...values),hi=Math.max(...values);
          assert(Math.abs(lo)<1e-12&&Math.abs(hi-lo-expected[i])<1e-10,"native box local chart size mismatch");
        }
        if(cmd.type==="box")assert.deepEqual(body.placement,cmd.placement);
        else assert.deepEqual(body.placement.origin,Object.fromEntries(["x","y","z"].map((k,i)=>[k,cmd.origin_mm[i]/1000])));
        checkpoints++;
      }
      calls++;
    }
    console.log(JSON.stringify({case:row.case,calls:row.calls.length,boxes}));
  }
}
assert(checkpoints>0);
console.log(JSON.stringify({calls,checkpoints,decodedReplyParity:true,node:process.version}));
