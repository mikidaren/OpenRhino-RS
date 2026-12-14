// HANDLES_ONLY=1 node tools/cad-smoke/exact-box.cjs HANDLES_PORT [CANONICAL_ONLY_PORT]
module.exports=async function handles({p,run,save,open,canvas,wait,cmd,assert,disabled}) {
  await open(require("./legacy-exact-v4.json"));
  const before=await save();
  assert.equal(before.schemaVersion,5);
  const [a,b]=before.canonicalBodies;
  const intact=async()=>assert.deepEqual((await save()).canonicalBodies,[a,b]);
  await run("Top");await run("ZoomExtents");await wait(700);
  const pick=async(x,y)=>{
    const c=await canvas.boundingBox(), k=Math.min(c.width,c.height)/(1.08*Math.hypot(17,5.5,2));
    await p.keyboard.down("Control");await p.keyboard.down("Shift");
    await p.mouse.click(c.x+c.width/2+(x-8.5)*k,c.y+c.height/2-(y-1.25)*k);
    await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait();
    assert.match(await p.locator(".command-bar__log-text").last().textContent(),/Sub-object selected: Face/);
  };
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    window.handleOps=[];
    Worker.prototype.postMessage=function(data,...args) {
      if(data?.protocolVersion===1 && typeof data.op==="string"){
        window.handleOps.push(data.op);
        if(data.op==="commit" && window.inject){
          const receive=this.onmessage, fault=window.inject;
          window.inject=null;
          this.onmessage=event=>{
            // Rust really committed privately; delay delivery or simulate
            // a transport failure before the app receives this response.
            if(fault==="hold") window.oldAck=()=>receive.call(this,event);
            else this.dispatchEvent(new ErrorEvent("error"));
          };
        }
      }
      return post.call(this,data,...args);
    };
  });
  const ready=p.locator('[data-exact-preview="ready"]');
  const panel=p.locator("[data-exact-preview]");
  const preview=async body=>{
    await run("ExactResize -.05 Preview");
    await ready.waitFor({timeout:8000});
    assert.ok((await ready.innerText()).includes(body.shell.topFace));
  };
  const confirm=async()=>ready.getByRole("button",{name:"Confirm"}).press("Enter");
  const done=async()=>panel.waitFor({state:"detached",timeout:14000});
  const ops=async()=>p.evaluate(()=>window.handleOps);
  await pick(1,3);await preview(a);await intact();
  if(disabled){
    assert.deepEqual(await ops(),[]);
    assert.equal(await p.evaluate(()=>window.resizeRequests),1);
    await confirm();await done();assert.notDeepEqual((await save()).canonicalBodies[0],a);
    await run("Undo");await intact();console.log("PASS flag-off stateless canonical");return;
  }
  assert.deepEqual(await ops(),["open","preview"]);
  await p.evaluate(()=>window.inject="crash");
  await confirm();await done();
  const last=await p.locator(".command-bar__log-text").last().textContent();
  console.log("Worker failure",last);
  assert.match(last,/kernelUnavailable/);
  await intact();
  await preview(a);
  assert.deepEqual(await ops(),["open","preview","commit","open","preview"]);
  await p.evaluate(()=>window.inject="hold");
  await confirm();await p.waitForFunction(()=>!!window.oldAck,null,{timeout:14000});
  await intact();
  await cmd.press("Escape");await done();await intact();
  await pick(15,0);await preview(b);
  await p.evaluate(()=>window.oldAck());await wait();
  await intact();assert.ok((await ready.innerText()).includes(b.shell.topFace));
  await confirm();await done();
  const edited=await save();
  assert.deepEqual(edited.canonicalBodies[0],a);
  assert.deepEqual(edited.meshes[0],before.meshes[0]);
  assert.notDeepEqual(edited.canonicalBodies[1],b);
  assert.equal(edited.canonicalBodies[1].shell.topFace,b.shell.topFace);
  assert.ok(Math.abs(Math.max(...edited.meshes[1].positions.map(x=>x[2]))-1.95)<1e-6);
  assert.equal(await p.evaluate(()=>window.resizeRequests),0);
  const starts=async()=> (await ops()).filter(op=>op==="open").length;
  const initialStarts=await starts();
  await pick(1,3);await preview(a);await confirm();await done();
  assert.equal(await starts(),initialStarts,"hot resize must not hydrate again");
  const again=await save();
  assert.notDeepEqual(again.canonicalBodies[0],a);
  assert.deepEqual(again.canonicalBodies[1],edited.canonicalBodies[1]);
  await run("Undo");assert.deepEqual((await save()).canonicalBodies,edited.canonicalBodies);
  await run("Undo");await intact();
  await run("Redo");assert.deepEqual((await save()).canonicalBodies,edited.canonicalBodies);
  await pick(1,3);await preview(a);
  assert.equal(await starts(),initialStarts+1,"Undo must retire the old worker");
  await cmd.press("Escape");await done();
  await open(edited);assert.deepEqual((await save()).canonicalBodies,edited.canonicalBodies);
  console.log("PASS exact handles: two shells, pending Save, error, restart, stale ACK, Undo/Redo/reopen",await ops());
};
