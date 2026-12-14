// DIRECT_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT (WASM build).
// Delay dispatch, never synthesize a kernel response. Wait for the actual
// reply before checking that an obsolete completion could not publish.
module.exports = async function directExact({p,run,save,cmd,dims,assert}) {
  await p.evaluate(()=>{
    window.creations=[];
    const post=Worker.prototype.postMessage;
    Worker.prototype.postMessage=function(data,...args){
      if(!data?.input?.includes("createBox")) return post.call(this,data,...args);
      window.creations.push(()=>new Promise(resolve=>{
        const replied=e=>{
          if(e.data?.id!==data.id) return;
          this.removeEventListener("message",replied);
          resolve();
        };
        this.addEventListener("message",replied);
        post.call(this,data,...args);
      }));
    };
  });
  let count=0;
  const submit=async command=>{
    await run(command);
    await p.waitForFunction(i=>window.creations.length>i,count,{timeout:5000});
    return count++;
  };
  const release=i=>p.evaluate(index=>window.creations[index](),i);
  const empty=async()=>{
    const doc=await save();
    assert.equal(doc.schemaVersion,2);
    assert.deepEqual(doc.meshes,[]);
  };
  const first="ExactBox 6 4 3";
  for(const cancel of [()=>cmd.press("Escape"),()=>run("Top")]){
    const old=await submit(first);
    await cancel();
    await release(old);
    await empty();
    assert.match(await run("Undo"),/nothing to undo/);
  }
  for(const newerFirst of [false,true]){
    const a=await submit(first), b=await submit("ExactBox 4 2 1");
    await empty(); // Save is observational: B must still be eligible.
    if(!newerFirst) {await release(a); await empty();}
    await release(b);
    await p.getByText(/Rust Prism · 8 m³/).first().waitFor();
    const doc=await save();
    assert.equal(doc.schemaVersion,3);
    assert.deepEqual(dims(doc.meshes[0]),[[-2,2],[-1,1],[0,1]]);
    if(newerFirst) {
      await release(a);
      assert.deepEqual((await save()).exactBodies,doc.exactBodies);
    }
    await run("Undo"); await empty();
    assert.match(await run("Undo"),/nothing to undo/);
  }
  console.log("PASS direct Esc, camera, Save, both response orders, one Undo");
};
