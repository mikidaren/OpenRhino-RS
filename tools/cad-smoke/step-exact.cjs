// STEP_EXPORT_ONLY=1 STEP_PROOF_DIR=... node tools/cad-smoke/exact-box.cjs PORT [NO_STEP_PORT]
// Both builds need the canonical kernel; only PORT enables the AP214 proof.
const fs=require("node:fs"),path=require("node:path");
module.exports=async function stepExact({p,run,open,save,cmd,assert,disabled}){
  const output=process.env.STEP_PROOF_DIR;
  if(!output) throw Error("Set STEP_PROOF_DIR to an output directory for the downloaded files.");
  const command="ExactExportSTEP", nativeCommand="ExportSTEP";
  const isStep=d=>/\.st(?:e)?p$/i.test(d.suggestedFilename());
  const downloads=[];
  p.on("download",d=>{if(isStep(d)) downloads.push(d);});
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    window.stepProof={posted:0,held:0,hold:false};
    Worker.prototype.postMessage=function(data,...rest){
      const state=window.stepProof;
      if(typeof data?.input==="string" && data.input.startsWith("{") && JSON.parse(data.input)?.op==="exportPlanarStep"){
        state.posted++;
        if(state.hold){
          state.held++;
          state.release=()=>post.call(this,data,...rest);
          return;
        }
      }
      return post.call(this,data,...rest);
    };
  });
  const ring=(id,xy)=>({id,name:id,kind:"Polyline",layer:"Default",closed:true,points:xy.map(([x,y])=>({x,y,z:0}))});
  const profiles=[
    ring("wall",[[0,0],[6,0],[6,4],[0,4]]),
    ring("opening-1",[[2,1],[4,1],[4,2],[2,2]]),
    ring("opening-2",[[.5,2.5],[1.5,2.5],[1.5,3.5],[.5,3.5]])
  ];
  const base=await save();
  const project=d=>[d.schemaVersion,d.canonicalBodies,d.meshes,d.curves,d.archPropsMap];
  const noDownload=msg=>assert.equal(downloads.length,0,msg);
  async function body(n){
    const curves=profiles.slice(0,n+1);
    await open({...base,curves});
    await run("SelAll");await run("ExactExtrude 0.2 "+(n===1?"Hole":"Holes"));
    await p.getByText(new RegExp("Rust B-Rep · "+(n===1?"4[.]4":"4[.]2")+"(?:0+)? m³")).first().waitFor({timeout:6000});
    const d=await save();
    assert.equal(d.schemaVersion,5);assert.equal(d.canonicalBodies.length,1);
    assert.equal(d.canonicalBodies[0].faces.length,n===1?10:14);
    return {d,curves};
  }
  const first=await body(1);
  await run("SelNone");await run(command);noDownload("unselected export");
  await run("SelAll");await run(nativeCommand);noDownload("plain ExportSTEP must not bypass the existing guard");
  if(disabled){
    await run(command);
    await p.waitForTimeout(800);
    noDownload("mismatched or off feature cannot download a substitute");
    assert.deepEqual(project(await save()),project(first.d));
    console.log("PASS no STEP download on canonical build without the export opt-in");
    return;
  }
  for(const abort of ["Escape","SelNone","Open"]){
    await run("SelAll");
    const want=await p.evaluate(()=>{window.stepProof.hold=true;return window.stepProof.held+1;});
    await run(command);
    await p.waitForFunction(want=>window.stepProof.held===want,want,{timeout:4000});
    if(abort==="Escape") await cmd.press("Escape");
    else if(abort==="Open") await open(first.d);
    else await run(abort);
    await p.evaluate(()=>{window.stepProof.hold=false;window.stepProof.release();});
    await p.waitForTimeout(650);
    noDownload(abort+" must invalidate a delayed export");
    assert.deepEqual(project(await save()),project(first.d));
  }
  // Use the same create/select/save/undo sequence with and without
  // export. The current app can record selection itself in history.
  async function undoToCurves(before){
    for(let i=1;i<=4;i++){
      await run("Undo");
      const undone=await save();
      if(undone.schemaVersion===2){assert.deepEqual(undone.curves,before.curves);return i;}
      assert.deepEqual(project(undone),project(before.d));
    }
    throw Error("Undo never reached the original curves");
  }
  fs.mkdirSync(output,{recursive:true});
  for(const n of [1,2]){
    const control=await body(n);
    await run("SelAll");
    assert.deepEqual(project(await save()),project(control.d));
    const baselineUndos=await undoToCurves(control);
    const before=await body(n);
    await run("SelAll");
    const download=p.waitForEvent("download",{predicate:isStep,timeout:8000});
    await run(command);
    const file=await download;
    const target=path.join(output,n+".stp");
    await file.saveAs(target);
    assert.match(fs.readFileSync(target,"utf8"),/^ISO-10303-21;/);
    assert.deepEqual(project(await save()),project(before.d));
    assert.equal(await undoToCurves(before),baselineUndos,"export must not add any Undo step");
    for(let i=0;i<baselineUndos;i++) await run("Redo");
    assert.deepEqual(project(await save()),project(before.d));
  }
  assert.equal(downloads.length,2);
  console.log("PASS actual single/double-window AP214 downloads, old export refusal, Esc/Open/SelNone, Save and Undo/Redo");
};
