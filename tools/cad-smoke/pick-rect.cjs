// PICK_RECT_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT; VITE_CANONICAL_KERNEL=1
module.exports=async function pickRect({p,cmd,run,open,canvas,wait,assert}){
  const save=async()=>{
    const download=p.waitForEvent("download",{timeout:6000});
    await run("Save");
    return JSON.parse(require("node:fs").readFileSync(await (await download).path()));
  };
  const panel=p.locator("[data-exact-preview]");
  const drawing=p.locator('[data-exact-preview="drawing"]');
  const ready=p.locator('[data-exact-preview="ready"]');
  const command="ExactExtrude 3 Rect Preview";
  await run("ExactBox 4 0.25 3 Origin=2,0.125,0 Yaw=0");
  await p.getByText(/Rust B-Rep ·/).first().waitFor({timeout:7000});
  const one=await save();
  assert.equal(one.schemaVersion,5);
  const intact=async()=>{
    const d=await save();
    assert.deepEqual(d.canonicalBodies,one.canonicalBodies);
    assert.deepEqual(d.meshes,one.meshes);assert.deepEqual(d.curves,[]);
  };
  await open(one);
  await run("Perspective");
  assert.match(await run(command),/single Top view/);
  const fit=async()=>{await run("Top");await run("ZoomExtents");await wait(650)};
  await fit();
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    window.profiles=[];
    Worker.prototype.postMessage=function(data,...args){
      if(data?.input?.includes('"createWorldProfile"'))window.profiles.push(JSON.parse(data.input));
      return post.call(this,data,...args);
    };
  });
  const click=async(x,y)=>{
    const c=await canvas.boundingBox(),k=Math.min(c.width,c.height)/(1.08*Math.hypot(4,.25,3));
    await p.mouse.click(c.x+c.width/2+(x-2)*k,c.y+c.height/2-(y-.125)*k);await wait();
  };
  const first=async()=>{
    await run(command);await drawing.waitFor({timeout:5500});
    assert.match(await drawing.innerText(),/Pick first/);
    await click(1.04,-.97);
    assert.match(await drawing.innerText(),/Pick opposite/);
  };
  await first();await intact();
  await cmd.press("Escape");await wait();assert.equal(await panel.count(),0);
  await first();await run("Front");assert.equal(await panel.count(),0);
  await fit();await first();await open(one);assert.equal(await panel.count(),0);
  assert.equal(await p.evaluate(()=>window.profiles.length),0);
  await fit();await first();await click(2.96,-1.54);
  await ready.waitFor({timeout:6000});await intact();
  const calls=await p.evaluate(()=>window.profiles);
  assert.equal(calls.length,1);
  assert.deepEqual(calls[0].outer,[[1,-1.5,0],[3,-1.5,0],[3,-1,0],[1,-1,0],[1,-1.5,0]]);
  await ready.getByRole("button",{name:"Confirm"}).click();await wait();
  const pair=await save();
  assert.deepEqual(pair.canonicalBodies[0],one.canonicalBodies[0]);
  assert.equal(pair.canonicalBodies[1].shell.id,calls[0].shellId);
  assert.equal(pair.canonicalBodies.length,2);assert.deepEqual(pair.curves,[]);
  assert.match(await run("Volume"),/Volume total: 6 m³/);
  await run("Undo");await intact();
  await run("Redo");await open(pair);assert.deepEqual((await save()).canonicalBodies,pair.canonicalBodies);
  console.log("PASS two grid-snapped picks, Save, Esc, view, Open, one solve through Confirm, Undo/Redo and reopen");
};
