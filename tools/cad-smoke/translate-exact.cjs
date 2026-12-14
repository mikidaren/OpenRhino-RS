// TRANSLATE_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT; VITE_CANONICAL_KERNEL=1
module.exports=async function translate({p,run,save,open,canvas,wait,cmd,assert}){
  const load=async d=>{
    await open(d);
    await p.waitForFunction(()=>/Opened project/.test([...document.querySelectorAll(".command-bar__log-text")].at(-1)?.textContent),null,{timeout:7000});
  };
  await load(require("./legacy-exact-v4.json"));
  const original=await save();
  assert.equal(original.schemaVersion,5);
  const [a,b]=original.canonicalBodies;
  const expected=structuredClone(a);
  expected.placement.origin={x:2,y:.5,z:.25};
  const frame=async()=>{await run("Top");await run("ZoomExtents");await wait(700)};
  const click=async(x,y,moved=false,component=false)=>{
    const c=await canvas.boundingBox();
    const scale=Math.min(c.width,c.height)/(1.08*(moved?Math.hypot(15,6,2):Math.hypot(17,5.5,2)));
    if(component){await p.keyboard.down("Control");await p.keyboard.down("Shift")}
    await p.mouse.click(c.x+c.width/2+(x-(moved?9.5:8.5))*scale,c.y+c.height/2-(y-(moved?1.5:1.25))*scale);
    if(component){await p.keyboard.up("Shift");await p.keyboard.up("Control")}
    await wait();
  };
  const panel=p.locator('[data-exact-preview="ready"]');
  const move="ExactMove 2 .5 .25 Preview";
  const intact=async()=>assert.deepEqual((await save()).canonicalBodies,[a,b]);
  await run("SelAll");await run(move);assert.equal(await panel.count(),0);await intact();
  await run("SelNone");await frame();await click(1,3);
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    window.moves=[];
    Worker.prototype.postMessage=function(data,...args){
      const r=typeof data?.input==="string" && data.input.startsWith("{") && JSON.parse(data.input);
      if(r?.op==="translate"){
        window.moves.push([r.protocolVersion,r.body.shell.id,r.delta]);
        if(window.moves.length===1){
          window.releaseMove=()=>post.call(this,data,...args);
          return;
        }
      }
      return post.call(this,data,...args);
    };
  });
  await run(move);await p.waitForFunction(()=>!!window.releaseMove,null,{timeout:4000});
  await intact();await p.evaluate(()=>window.releaseMove());await panel.waitFor({timeout:6000});
  const origins=()=>p.evaluate(ids=>{
    const rows={};
    for(const scene of window.exactScenes)scene.traverseVisible(o=>{
      if(o.isMesh&&ids.includes(o.userData.meshId))rows[o.userData.meshId]=o.position.toArray();
    });
    return ids.map(id=>rows[id]);
  },[a.shell.id,b.shell.id]);
  await wait(600);assert.deepEqual(await origins(),[[2,.5,.25],[15,0,0]]);
  await intact();await cmd.press("Escape");await wait(500);await intact();
  assert.deepEqual(await origins(),[[0,0,0],[15,0,0]]);
  await run(move);await panel.waitFor({timeout:6000});
  assert.match(await panel.innerText(),/4[.]4 m³/);
  await panel.getByRole("button",{name:"Confirm"}).press("Enter");await wait();
  const moved=await save();
  assert.deepEqual(moved.canonicalBodies,[expected,b]);
  assert.deepEqual(moved.meshes[1],original.meshes[1]);
  assert.deepEqual(await p.evaluate(()=>window.moves),Array(2).fill([1,a.shell.id,[2,.5,.25]]));
  await run("Undo");await intact();
  await load(moved);assert.deepEqual((await save()).canonicalBodies,[expected,b]);
  await frame();await click(5,2,true,true);
  const log=()=>p.locator(".command-bar__log-text").last().textContent();
  assert.match(await log(),/Sub-object selection cleared/);
  await click(3,3.5,true,true);assert.match(await log(),/Sub-object selected: Face/);
  await run("ExactResize -.05 Preview");await panel.waitFor({timeout:6000});
  assert.ok((await panel.innerText()).includes(a.shell.topFace));
  await cmd.press("Escape");
  console.log("PASS canonical world move",a.shell.topFace,"hole misses, neighbour preserved, pending Save / Escape / Undo / reopen");
};
