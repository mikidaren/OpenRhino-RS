// PROFILE_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT (WASM build).
module.exports = async function profile({p,run,save,open,canvas,wait,assert}) {
  const curve = {id:"test-L",name:"L",layer:"Default",kind:"Polyline",closed:true,
    points:[[-3,-3],[3,-3],[3,-1],[-1,-1],[-1,3],[-3,3]].map(([x,y])=>({x,y,z:0}))};
  const source = {...await save(),curves:[curve]};
  assert.equal(source.schemaVersion,2);
  await open(source);
  const original = await save();
  const intact = async () => {
    const saved = await save();
    assert.equal(saved.schemaVersion,2);
    assert.deepEqual(saved.curves,original.curves);
    assert.deepEqual(saved.meshes,[]);
  };
  await run("SelNone"); await run("ExactExtrude 2"); await intact();
  await run("SelAll");
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    Worker.prototype.postMessage=function(data,...args){
      if(data?.input?.includes("createProfile")){
        Worker.prototype.postMessage=post;
        window.releaseCreation=()=>post.call(this,data,...args);
        return;
      }
      return post.call(this,data,...args);
    };
  });
  await run("ExactExtrude 2");
  await p.waitForFunction(()=>!!window.releaseCreation,null,{timeout:4500});
  await run("SelNone"); await p.evaluate(()=>window.releaseCreation()); await wait(700);
  await intact();
  await run("SelAll"); await run("ExactExtrude 2"); await wait(600);
  const created = await save();
  assert.equal(created.schemaVersion,3);
  assert.equal(created.exactBodies[0].version,3);
  assert.deepEqual(created.curves,[]);
  assert.equal(created.meshes.length,1);
  assert.equal(created.meshes[0].indices.length,60);
  const top=created.exactBodies[0].body.shellId+"/face/z+";
  await run("Undo"); await intact();
  await run("Redo");
  assert.deepEqual((await save()).exactBodies,created.exactBodies);
  const pick = async () => {
    await run("Top"); await run("ZoomExtents"); await wait(700);
    const c=await canvas.boundingBox();
    const click=async(f)=>{
      await p.keyboard.down("Control");await p.keyboard.down("Shift");
      await p.mouse.click(c.x+c.width*.51,c.y+c.height*f);
      await p.keyboard.up("Shift");await p.keyboard.up("Control");
      await wait(350);
    };
    // Center is in the missing quadrant; the lower limb contains actual cap triangles.
    await click(.5);
    const last = p.locator(".command-bar__log-text").last();
    assert.match(await last.textContent(),/Sub-object selection cleared/);
    assert.equal(await p.evaluate(()=>window.exactScenes.some(scene=>scene.getObjectByName("SubObjectHighlightFill"))),false);
    console.log("Notch clear");
    assert.equal(await p.locator('[data-exact-preview="ready"]').count(),0);
    await click(.7);
    assert.match(await last.textContent(), /Sub-object selected: Face/);
    const highlight=await p.evaluate(()=>window.exactScenes.map(s=>s.getObjectByName("SubObjectHighlightFill"))
      .find(Boolean)?.geometry.getAttribute("position").count);
    assert.equal(highlight,12); // four triangles form the actual L, not a rectangular overlay
    console.log("Cap highlight vertices",highlight);
  };
  await pick();
  await run("ExactResize 1 Preview");
  const ready=p.locator('[data-exact-preview="ready"]');
  await ready.waitFor({timeout:5000});
  assert.ok((await ready.innerText()).includes(top));
  await wait(650);
  const displayed=await p.evaluate(shell=>{
    const tops=[];
    for (const scene of window.exactScenes) scene.traverseVisible(node=>{
      if(node.isMesh && node.userData.meshId===shell) {
        const pos=node.geometry.getAttribute("position");
        tops.push(Math.max(...Array.from({length:pos.count},(_,i)=>pos.getZ(i)))+node.position.z);
      }
    });
    return tops;
  }, created.exactBodies[0].body.shellId);
  assert.deepEqual(displayed,[3]);
  console.log("Preview height",displayed);
  assert.deepEqual((await save()).exactBodies,created.exactBodies);
  await ready.getByRole("button",{name:"Confirm"}).press("Enter"); await wait();
  const edited = await save();
  await run("Volume");
  await p.getByText(/60 m³/).first().waitFor({timeout:4000});
  await run("Undo");assert.deepEqual((await save()).exactBodies,created.exactBodies);
  await open(edited);
  await pick();
  await run("ExactResize -1");
  await p.waitForFunction(id=>[...document.querySelectorAll(".command-bar__log-text")].at(-1)?.textContent.includes(id),top,{timeout:6000});
  assert.deepEqual((await save()).exactBodies,created.exactBodies);
  console.log("PASS profile",top);
};
