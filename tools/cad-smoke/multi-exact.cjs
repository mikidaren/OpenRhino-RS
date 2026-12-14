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
  assert.match(await run("Move 0,0,0 10,0,0"),/mesh commands disabled/);
  same(await save(),both);
  const empty=async()=>{
    const doc=await save();
    assert.equal(doc.schemaVersion,2);
    assert.deepEqual(doc.meshes,[]);
    assert.equal(doc.exactBodies,undefined);
  };
  await run("Delete");await empty();
  await run("Undo");same(await save(),both);
  await run("Redo");await empty();
  await run("Undo");same(await save(),both);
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
  await frame();
  // Pick the placed neighbour by its visible shell, not by an internal ID.
  const clickB=async()=>{
    const c=await canvas.boundingBox();
    const scale=Math.min(c.width,c.height)/(1.08*Math.hypot(17,5.5,2));
    await p.mouse.click(c.x+c.width/2+(15.25-8.5)*scale,c.y+c.height/2-(.2-1.25)*scale);
    await wait();
  };
  if(process.env.MOVE_ONLY==="1") {
    await run("SelAll");
    assert.match(await run("ExactMove 1 0 0"),/whole placed/);
    await run("SelNone");await clickB();
    await run("ExactMove 100000000 0 0 Preview");
    await panel.waitFor({timeout:5000});
    const anchor=await p.evaluate(id=>{
      let x;
      for(const scene of window.exactScenes)scene.traverseVisible(o=>{
        if(o.isMesh&&o.userData.meshId===id)x=o.position.x;
      });
      return x;
    },b);
    assert.equal(anchor,100000015);
    same(await save(),both);await cmd.press("Escape");same(await save(),both);
    await run("ExactMove .25 -.125 1.5 Preview");
    await panel.waitFor({timeout:5000});
    assert.match(await panel.innerText(),/24 m³/);
    same(await save(),both);await confirm();
    const moved=await save();
    assert.deepEqual(pair(moved,a),pair(both,a));
    const expected=structuredClone(body(both,b));
    expected.body.placement.origin=[15.25,-.125,1.5];
    assert.deepEqual(body(moved,b),expected);
    await run("Undo");same(await save(),both);
    await open(moved);same(await save(),moved);await frame();
    await preview(b,.2,3);await cmd.press("Escape");
    assert.match(await run("ExactMove 1 0 0"),/whole placed/);
    await run("SelNone");await clickB();
    await p.evaluate(()=>window.holdResize=true);
    await run("ExactMove 1 0 0");await p.waitForFunction(()=>!!window.releaseResize);
    await run("SelNone");await p.evaluate(()=>window.releaseResize());await wait(500);
    same(await save(),moved);
    for(const key of ["lockedMeshIds","hiddenMeshIds"]){
      await open({...moved,[key]:[b]});await run("SelAll");
      assert.match(await run("ExactMove 1 0 0"),/whole placed|Unlock/);
      same(await save(),moved);
    }
    console.log("PASS exact world move: neighbour, far preview, Escape, Undo, reopen, face, late, locked, hidden");
    return;
  }
  await clickB();
  await p.keyboard.press("Delete");await wait();
  const survivor=await save();
  assert.equal(survivor.schemaVersion,3);same(survivor,single);
  await run("Undo");same(await save(),both);
  await run("Redo");same(await save(),single);
  await run("Undo");same(await save(),both);
  await frame();await preview(b,.2,1.5);
  // Esc withdraws the candidate; a remaining face pick is not a whole object.
  await cmd.press("Escape");
  assert.match(await run("Delete"),/whole exact solids/);
  same(await save(),both);
  await run("SelNone");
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
  await open({...both,lockedMeshIds:[a]});await frame();await clickB();
  await p.keyboard.press("Backspace");await wait();
  assert.match(await p.locator(".command-bar__log-text").last().textContent(),/removed 1 exact solid/);
  const locked=await save();
  same(locked,single);assert.deepEqual(locked.lockedMeshIds,[a]);
  await run("Unlock");await run("SelAll");await run("Delete");await empty();
  await run("Undo");same(await save(),single);
  // Locking a layer clears the whole-object pick. Delete must neither
  // choose the last body nor insert a history step before Undo of the lock.
  await p.locator("aside").getByRole("button",{name:"Layers",exact:true}).press("Enter");
  await p.getByRole("button",{name:"Lock layer Default",exact:true}).press("Enter");
  assert.match(await run("Delete"),/whole exact solids/);
  const protectedDoc=await save();
  same(protectedDoc,single);assert.deepEqual(protectedDoc.lockedMeshIds,[a]);
  await run("Undo");
  const unlocked=await save();
  same(unlocked,single);assert.deepEqual(unlocked.lockedMeshIds??[],[]);
  console.log("PASS independent exact bodies and deletion",a,b);
};
