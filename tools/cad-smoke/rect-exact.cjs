// RECT_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT; VITE_CANONICAL_KERNEL=1
module.exports=async function rectangle({p,run,open,save,cmd,canvas,wait,assert}){
  const base=await save();
  await run("ExactBox 4 0.25 3 Origin=2,0.125,0 Yaw=0");
  await p.getByText(/Rust B-Rep ·/).first().waitFor({timeout:7000});
  const one=await save(),[old]=one.canonicalBodies;
  assert.equal(one.schemaVersion,5);
  const read=async()=>{
    const download=p.waitForEvent("download");
    await run("Save File=proof.openrhino.json");
    return JSON.parse(require("node:fs").readFileSync(await (await download).path()));
  };
  const original=async()=>{
    const current=await read();
    assert.deepEqual(current.canonicalBodies,[old]);
    assert.deepEqual(current.curves,[]);assert.deepEqual(current.meshes,one.meshes);
  };
  const ready=p.locator('[data-exact-preview="ready"]'),panel=p.locator("[data-exact-preview]");
  const command="ExactExtrude 3 Rect 6,0 10,0.25 Preview";
  const start=async()=>{
    await run(command);await ready.waitFor({timeout:6500});
    assert.match(await ready.innerText(),/Save excludes/);
  };
  const confirm=async()=>{
    await ready.getByRole("button",{name:"Confirm"}).click();
    await panel.waitFor({state:"detached",timeout:5000});await wait();
  };
  await open(one);
  for(const left of [4,3,4.00000001]){
    assert.match(await run(command.replace("6,0",left+",0")),/clear X or Y gap/);
    assert.equal(await panel.count(),0);
  }
  await original();await start();await original();
  await cmd.press("Escape");await wait();assert.equal(await panel.count(),0);
  await start();await run("Volume");assert.equal(await panel.count(),0);
  await original();assert.match(await run("Undo"),/nothing to undo/);

  // Delay a real solve, save while pending, then revoke the entire ticket.
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    Worker.prototype.postMessage=function(data,...rest){
      if(!data?.input?.includes('"createWorldProfile"')) return post.call(this,data,...rest);
      Worker.prototype.postMessage=post;
      this.addEventListener("message",({data:reply})=>{
        if(reply.id===data.id)window.rectReturned=JSON.parse(reply.output).ok;
      });
      window.releaseRect=()=>post.call(this,data,...rest);
    };
  });
  await run(command);await p.waitForFunction(()=>!!window.releaseRect,null,{timeout:6000});
  await original();assert.match(await panel.innerText(),/Save excludes/);
  await open(base);await p.evaluate(()=>window.releaseRect());
  await p.waitForFunction(()=>window.rectReturned===true,null,{timeout:6500});
  assert.equal(await panel.count(),0);assert.deepEqual((await read()).meshes,[]);
  assert.match(await run("Undo"),/nothing to undo/);

  await open(one);await start();await confirm();
  const two=await read(),[first,second]=two.canonicalBodies;
  assert.equal(two.canonicalBodies.length,2);assert.notEqual(first.shell.id,second.shell.id);
  assert.deepEqual(first,old);assert.deepEqual(two.meshes[0],one.meshes[0]);
  assert.deepEqual(second.placement.origin,{x:6,y:0,z:0});assert.deepEqual(two.curves,[]);
  await run("Undo");await original();
  await run("Redo");assert.deepEqual((await read()).canonicalBodies,[first,second]);
  await open(two);
  assert.match(await run("Volume"),/Volume total: 6 m³/);
  await run("Top");await run("ZoomExtents");await wait(650);
  const c=await canvas.boundingBox(),k=Math.min(c.width,c.height)/(1.08*Math.hypot(10,.25,3));
  for(const i of [1,0]){
    await p.keyboard.down("Control");await p.keyboard.down("Shift");
    await p.mouse.click(c.x+c.width/2+(i?3:-3)*k,c.y+c.height/2);
    await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait(350);
    await run("ExactResize +0.5 Preview");await ready.waitFor({timeout:6000});
    assert.ok((await ready.innerText()).includes(two.canonicalBodies[i].shell.topFace));
    await confirm();
    const changed=await read();
    assert.deepEqual(changed.canonicalBodies[1-i],two.canonicalBodies[1-i]);
    assert.deepEqual(changed.meshes[1-i],two.meshes[1-i]);
    assert.match(await run("Volume"),/Volume total: 6[.]5 m³/);
    await run("Undo");assert.deepEqual((await read()).canonicalBodies,two.canonicalBodies);
    await cmd.press("Escape");await wait();
  }
  console.log("PASS Rect: no saved drafts, revoke, stale worker, second wall, undo/redo, reopen, both picks");
};
