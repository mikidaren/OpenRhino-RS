// MULTI_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT (WASM build).
module.exports=async function multi({p,run,save,open,canvas,wait,cmd,assert}) {
  const curve=(id,xy)=>({id,name:id,kind:"Polyline",layer:"Default",closed:true,points:xy.map(([x,y])=>({x,y,z:0}))});
  const slab=curve("slab",[[0,0],[6,0],[6,4],[0,4]]);
  const hole=curve("opening",[[2,1],[4,1],[4,2],[2,2]]);
  await open({...await save(),curves:[hole,slab]});
  await run("SelAll");await run("ExactExtrude 0.2 Hole");
  await p.getByText(/Rust Prism · 4[.]4/).first().waitFor({timeout:6000});
  const single=await save();
  assert.equal(single.schemaVersion,3);
  await run("ExactBox 4 3 2 Origin=15,0,0 Yaw=0");
  await p.getByText(/Rust Prism · 24/).first().waitFor({timeout:6000});
  const both=await save();
  assert.equal(both.schemaVersion,4);
  const [a,b]=both.meshes.map(m=>m.id);
  assert.ok(a&&b&&a!==b);
  assert.deepEqual(both.exactBodies.map(r=>r.version),[4,2]);
  const body=(d,id)=>d.exactBodies.find(r=>(r.body.local??r.body).shellId===id);
  const pair=(d,id)=>[body(d,id),d.meshes.find(m=>m.id===id)];
  const same=(d,original)=>{assert.deepEqual(d.exactBodies,original.exactBodies);assert.deepEqual(d.meshes,original.meshes);};
  assert.deepEqual(pair(both,a),pair(single,a));
  await run("Undo");same(await save(),single);
  await run("Redo");same(await save(),both);
  await run("SelAll");
  for(const command of ["Delete","Move 0,0,0 10,0,0"]) {
    assert.match(await run(command),/mesh commands disabled/);
    same(await save(),both);
  }
  await run("SelNone");
  const frame=async()=>{await run("Top");await run("ZoomExtents");await wait(650);};
  const panel=p.locator('[data-exact-preview="ready"]');
  const preview=async(id,da,db,solo=false)=>{
    const c=await canvas.boundingBox();
    // Top: bounds [0,17] x [-1.5,4] x [0,2], orthographic fit.
    const scale=Math.min(c.width,c.height)/(1.08*Math.hypot(17,5.5,2));
    const x=c.x+c.width/2+(solo?2:((id===a?1:15.25)-8.5)*scale);
    const y=c.y+c.height/2-(solo?2:((id===a?3:0.2)-1.25)*scale);
    await p.keyboard.down("Control");await p.keyboard.down("Shift");
    await p.mouse.click(x,y);
    await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait(450);
    assert.match(await p.locator(".command-bar__log-text").last().textContent(),/Sub-object selected: Face/);
    await run("ExactResize "+(id===a?"-0.05":"-0.5")+" Preview");
    await panel.waitFor({timeout:5000});
    assert.ok((await panel.innerText()).includes(id+"/face/z+"));
    await wait(700);
    const shown=await p.evaluate(ids=>{
      const result=[];
      for(const scene of window.exactScenes)scene.traverseVisible(o=>{
        if(!o.isMesh||!ids.includes(o.userData.meshId))return;
        const pos=o.geometry.getAttribute("position");
        const z=Array.from({length:pos.count},(_,i)=>pos.getZ(i)+o.position.z);
        result.push([o.userData.meshId,Math.max(...z)]);
      });
      return result;
    },[a,b]);
    console.log("Preview",id,shown);
    assert.equal(shown.length,solo?1:2);
    for(const [target,height] of (solo?[[b,db]]:[[a,da],[b,db]]))
      assert.ok(Math.abs(shown.find(row=>row[0]===target)[1]-height)<1e-6);
  };
  const confirm=async()=>{await panel.getByRole("button",{name:"Confirm"}).press("Enter");await wait();};
  await frame();await preview(a,.15,2);same(await save(),both);
  await cmd.press("Escape");same(await save(),both);
  await preview(b,.2,1.5);same(await save(),both);await confirm();
  const changedB=await save();
  assert.deepEqual(pair(changedB,a),pair(both,a));assert.notDeepEqual(body(changedB,b),body(both,b));
  await run("Undo");same(await save(),both);
  await open(both);same(await save(),both);await frame();
  await preview(a,.15,2);await confirm();
  const changedA=await save();
  assert.deepEqual(pair(changedA,b),pair(both,b));assert.notDeepEqual(body(changedA,a),body(both,a));
  // A valid but different first body must not publish if the second read fails.
  const bad=structuredClone(both);bad.exactBodies[1].body.local.solid={broken:true};
  await open(bad);await p.getByText(/invalidBody/).first().waitFor({timeout:5000});
  same(await save(),changedA);
  await run("Undo");same(await save(),both);
  for(const key of ["lockedMeshIds","hiddenMeshIds"]) {
    await open({...both,[key]:[a]});await frame();
    await preview(b,.2,1.5,key==="hiddenMeshIds");await confirm();
    const saved=await save();assert.deepEqual(saved[key],[a]);same(saved,changedB);
  }
  console.log("PASS independent exact bodies",a,b);
};
