// PIERCED_SIDE_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT
module.exports=async function piercedSide({p,run,open,save,canvas,wait,cmd,assert}){
  // Seed through the same native CLI as scripts/test-canonical.mjs so this
  // acceptance test isolates document open and the actual viewport edit.
  const {execFileSync}=require("node:child_process"),{resolve}=require("node:path");
  const exe=resolve(__dirname,"../kernel-smoke/target/release/kernel-smoke"+(process.platform==="win32"?".exe":""));
  const seed=JSON.parse(execFileSync(exe,["--body"],{input:JSON.stringify({
    protocolVersion:1,unit:"m",op:"createProfile",shellId:"opening-wall",
    outer:[[0,0],[8,0],[8,6],[0,6]],inner:[[2,2],[3,2],[3,3],[2,3]],height:3
  })}));
  assert.equal(seed.ok,true);
  assert.equal(seed.localTopology.volume,141);
  const base=await save();
  const load=async doc=>{
    await open(doc);
    await p.waitForFunction(()=>/Opened project/.test([...document.querySelectorAll(".command-bar__log-text")].at(-1)?.textContent));
  };
  await load({...base,schemaVersion:5,canonicalBodies:[seed.body],
    meshes:[{...seed.localMesh,layer:"Default"}]});
  const [body]=(await save()).canonicalBodies;
  assert.deepEqual(body,seed.body);
  await run("Right");await run("ZoomExtents");await wait(500);
  const pick=async(x,y)=>{
    await p.keyboard.down("Control");await p.keyboard.down("Shift");
    await p.mouse.click(x,y);
    await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait();
  };
  const v=await canvas.boundingBox();
  await pick(v.x+v.width/2,v.y+v.height/2);
  await run("ExactResize 0.5 Preview");
  const ready=p.locator('[data-exact-preview="ready"]');
  const face=body.faces.find(f=>f.id.endsWith("/face/wall/1")).id;
  await ready.waitFor();
  assert.match(await ready.innerText(),/150 m³/);
  assert.ok((await ready.innerText()).includes(face));
  assert.deepEqual((await save()).canonicalBodies,[body]);
  await cmd.press("Escape");await ready.waitFor({state:"detached"});
  assert.deepEqual((await save()).canonicalBodies,[body]);
  await run("ExactResize 0.5 Preview");await ready.waitFor();
  await ready.getByRole("button",{name:"Confirm"}).press("Enter");
  await ready.waitFor({state:"detached"});
  const changed=await save(), expected=structuredClone(body);
  for(const row of expected.vertices) if(row.point[0]===8) row.point[0]=8.5;
  assert.deepEqual(changed.canonicalBodies,[expected]);
  await run("Undo");
  assert.deepEqual((await save()).canonicalBodies,[body]);
  await run("Redo");
  assert.deepEqual((await save()).canonicalBodies,[expected]);
  await p.reload();await canvas.waitFor();await load(changed);assert.deepEqual((await save()).canonicalBodies,[expected]);
  assert.match(await run("Volume"),/Volume total: 150/);
  await run("Top");await run("ZoomExtents");await wait(500);
  const c=await canvas.boundingBox(), s=Math.min(c.width,c.height)/(1.08*Math.hypot(8.5,6,3));
  const pickTop=(x,y)=>pick(c.x+c.width/2+(x-4.25)*s,c.y+c.height/2-(y-3)*s);
  const log=()=>p.locator(".command-bar__log-text").last().textContent();
  await pickTop(2.5,2.5);assert.match(await log(),/Sub-object selection cleared/);
  await pickTop(4,1);assert.match(await log(),/Sub-object selected: Face/);
  console.log("PASS exact rectangular wall width 141 → 150 m³; hole preserved, Esc / Undo / Redo / cold reopen");
};

