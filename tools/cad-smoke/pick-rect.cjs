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
  const click=async(x,y,cy=.125,span=.25)=>{
    const c=await canvas.boundingBox(),k=Math.min(c.width,c.height)/(1.08*Math.hypot(4,span,3));
    await p.mouse.click(c.x+c.width/2+(x-2)*k,c.y+c.height/2-(y-cy)*k);await wait();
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
  const same=async expected=>{
    const actual=await save();
    assert.deepEqual(actual.canonicalBodies,expected.canonicalBodies);
    assert.deepEqual(actual.meshes,expected.meshes);assert.deepEqual(actual.curves,[]);
  };
  // Both paths now start with two neighbours. Touching either one fails
  // before any Rust solve, even though the other has plenty of space.
  for(const corners of ["1,0.25 3,1","1,-1 3,-0.5"]){
    assert.match(await run("ExactExtrude 3 Rect "+corners+" Preview"),/clear X or Y gap/);
    assert.equal(await panel.count(),0);
  }
  assert.equal(await p.evaluate(()=>window.profiles.length),1);
  for(const picked of [false,true]){
    if(picked){
      await fit();await run(command);await drawing.waitFor({timeout:5500});
      await click(1.04,.47,-.625,1.75);await same(pair);
      await click(2.96,1.04,-.625,1.75);
    } else await run("ExactExtrude 3 Rect 1,0.5 3,1 Preview");
    await ready.waitFor({timeout:6000});await same(pair);
    const solves=await p.evaluate(()=>window.profiles);
    assert.equal(solves.length,picked?3:2);
    assert.deepEqual(solves.at(-1).outer,[[1,.5,0],[3,.5,0],[3,1,0],[1,1,0],[1,.5,0]]);
    await ready.getByRole("button",{name:"Confirm"}).click();await wait();
    const three=await save();
    assert.equal(three.canonicalBodies.length,3);assert.equal(three.meshes.length,3);
    assert.deepEqual(three.canonicalBodies.slice(0,2),pair.canonicalBodies);
    assert.deepEqual(three.meshes.slice(0,2),pair.meshes);
    assert.equal(three.canonicalBodies[2].shell.id,solves.at(-1).shellId);
    assert.match(await run("Volume"),/Volume total: 9 m³/);
    await run("Undo");await same(pair);
    await run("Redo");await same(three);
    await open(three);await same(three);
    assert.match(await run("ExactExtrude 3 Rect 6,0 8,1 Preview"),/one or two visible canonical/);
    assert.equal(await panel.count(),0);
    if(!picked)await open(pair);
  }
  console.log("PASS Rect: snapped second, typed and snapped third, both neighbour guards, Save, Esc, Undo/Redo and reopen");
};
