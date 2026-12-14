// DIRECT_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT (WASM build).
// Delay dispatch, never synthesize a kernel response. Wait for the actual
// reply before checking that an obsolete completion could not publish.
module.exports = async function directExact({p,run,save,open,cmd,dims,assert}) {
  // Cold selection errors must not briefly offer a pending preview or
  // let layout invalidation consume the explanation.
  const requests=[];
  p.on("request",request=>{if(/prism(Pilot|\.worker)/.test(request.url())) requests.push(request.url());});
  await p.evaluate(()=>{
    window.panels=0;
    window.watch=new MutationObserver(records=>{
      for(const record of records) for(const node of record.addedNodes)
        if(node.matches?.("[data-exact-preview]")) window.panels++;
    });
    window.watch.observe(document.body,{childList:true,subtree:true});
  });
  await run("ExactMove 1 0 0 Preview");
  await p.getByText(/ExactMove: Select one whole placed ExactBox/).first().waitFor({timeout:4000});
  await run("ExactResize 1 Preview");
  await p.getByText(/ExactResize: .*face/).first().waitFor({timeout:4000});
  assert.equal(await p.evaluate(()=>{window.watch.disconnect();return window.panels;}),0);
  assert.deepEqual(requests,[]);
  console.log("PASS synchronous refusal, no exact imports, worker or panel");
  assert.equal(await p.locator("[data-exact-preview]").count(),0);
  assert.equal((await save()).meshes.length,0);
  assert.match(await run("Undo"),/nothing to undo/);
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
  const old=await submit(first);
  await open({...await save(),name:"Replacement"});
  await p.getByText(/Opened project .*Replacement/).first().waitFor({timeout:4000});
  await release(old);await empty();
  assert.match(await run("Undo"),/nothing to undo/);
  console.log("PASS direct late reply after replacement");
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
