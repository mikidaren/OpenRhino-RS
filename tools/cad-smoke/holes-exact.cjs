// HOLES_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT [LEGACY_PORT] (VITE_CANONICAL_KERNEL=1).
module.exports=async function holes({p,run,open,save,canvas,wait,cmd,assert,disabled}){
  const outline=(id,xy)=>({id,name:id,kind:"Polyline",closed:true,layer:"Default",points:xy.map(([x,y])=>({x,y,z:0}))});
  const u=outline("slab",[[0,0],[8,0],[8,6],[5,6],[5,2],[3,2],[3,6],[0,6]]);
  const left=outline("left",[[1,1],[2,1],[2,3],[1,3]]);
  const right=outline("right",[[6,5],[7,5],[7,2],[6,2]]);
  const base=await save(),runHoles="ExactExtrude 0.2 Holes";
  const load=async doc=>{
    await open(doc);
    await p.waitForFunction(()=>/Opened project/.test([...document.querySelectorAll(".command-bar__log-text")].at(-1)?.textContent),null,{timeout:7000});
  };
  const intact=async curves=>{
    const doc=await save();
    assert.equal(doc.schemaVersion,2);assert.deepEqual(doc.curves,curves);assert.deepEqual(doc.meshes,[]);
  };
  const curves=[right,u,left];
  if(disabled){
    await load({...base,curves});await run("SelAll");
    for(let i=0;i<2;i++)assert.match(await run(runHoles),/requires the canonical B-Rep kernel/);
    await intact(curves);
    console.log("PASS legacy reader keeps three selected rings; no fallback");
    return;
  }
  for(const bad of [outline("notch",[[3.5,3],[4.5,3],[4.5,4],[3.5,4]]),
                    outline("overlap",[[1.5,1],[2.5,1],[2.5,2],[1.5,2]])]){
    const curves=[bad,u,left];
    await load({...base,curves});await run("SelAll");await run(runHoles);
    await p.waitForFunction(()=>/invalidProfile/.test([...document.querySelectorAll(".command-bar__log-text")].at(-1)?.textContent),null,{timeout:6000});
    await intact(curves);
  }
  await load({...base,curves,lockedCurveIds:["left"]});await run("SelAll");await run(runHoles);await intact(curves);
  await load({...base,curves});await run("SelAll");await run("ExactExtrude 0.2 Hole");await intact(curves);
  await run(runHoles);
  await p.getByText(/Rust B-Rep · 7(?:[.]0+)? m³/).first().waitFor({timeout:6000});
  const created=await save();
  assert.equal(created.schemaVersion,5);assert.equal(created.exactBodies,undefined);
  assert.deepEqual(created.curves,[]);assert.equal(created.meshes[0].indices.length,68*3);
  const [body]=created.canonicalBodies;
  assert.equal(body.faces.length,18);
  assert.equal(body.faces.find(f=>f.id===body.shell.topFace).loops.length,3);
  await run("Undo");await intact(curves);await run("Redo");
  assert.deepEqual((await save()).canonicalBodies,[body]);
  const pick=async height=>{
    await run("Top");await run("ZoomExtents");await wait(650);
    const c=await canvas.boundingBox(),s=Math.min(c.width,c.height)/(1.08*Math.hypot(8,6,height));
    const click=async (x,y)=>{
      await p.keyboard.down("Control");await p.keyboard.down("Shift");
      await p.mouse.click(c.x+c.width/2+(x-4)*s,c.y+c.height/2-(y-3)*s);
      await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait(350);
      return p.evaluate(()=>window.exactScenes.map(scene=>scene.getObjectByName("SubObjectHighlightFill"))
        .find(Boolean)?.geometry.getAttribute("position").count??0);
    };
    for(const [x,y] of [[1.5,2],[6.5,3.5],[4,4]])assert.equal(await click(x,y),0);
    assert.equal(await click(4,1),54);
  };
  await pick(.2);await run("ExactResize -.05 Preview");
  const ready=p.locator('[data-exact-preview="ready"]');
  await ready.waitFor({timeout:6000});assert.ok((await ready.innerText()).includes(body.shell.topFace));
  assert.deepEqual((await save()).canonicalBodies,[body]);
  await ready.getByRole("button",{name:"Confirm"}).press("Enter");
  await ready.waitFor({state:"detached",timeout:6000});
  const changed=await save();
  await load(changed);assert.deepEqual((await save()).canonicalBodies,changed.canonicalBodies);
  assert.match(await run("Volume"),/Volume total: 5[.]25/);
  await pick(.15);await run("ExactResize .05 Preview");
  await ready.waitFor({timeout:6000});assert.ok((await ready.innerText()).includes(body.shell.topFace));
  await cmd.press("Escape");assert.deepEqual((await save()).canonicalBodies,changed.canonicalBodies);
  console.log("PASS U slab 7 → 5.25; two voids and notch miss, 18-triangle cap, Undo three rings and reopen");
};
