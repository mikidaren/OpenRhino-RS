// NORMAL_ONLY=1 node tools/cad-smoke/exact-box.cjs HANDLES_PORT
module.exports=async function normal({p,run,save,open,canvas,wait,cmd,assert}) {
  await open(require("./legacy-exact-v4.json"));
  await p.waitForFunction(()=>[...document.querySelectorAll(".command-bar__log-text")].some(el=>/Opened project/.test(el.textContent)),null,{timeout:10000});
  const before=await save();
  assert.equal(before.schemaVersion,5);
  const [a,b]=before.canonicalBodies;
  const intact=async()=>assert.deepEqual((await save()).canonicalBodies,[a,b]);
  const pick=async(x,y)=>{
    const c=await canvas.boundingBox(), k=Math.min(c.width,c.height)/(1.08*Math.hypot(17,5.5,2));
    await p.keyboard.down("Control");await p.keyboard.down("Shift");
    await p.mouse.click(c.x+c.width/2+(x-8.5)*k,c.y+c.height/2-(y-1.25)*k);
    await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait();
    assert.match(await p.locator(".command-bar__log-text").last().textContent(),/Sub-object selected: Face/);
  };
  // Also set LIVE_DRAG=1 for a VITE_EXACT_LIVE_DRAG=1 build.
  const collapse=process.env.COLLAPSE_ONLY==="1";
  const live=process.env.LIVE_DRAG==="1";
  const ready=p.locator('[data-exact-preview="ready"]');
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    window.handleOps=[];
    window.distances=[];
    Worker.prototype.postMessage=function(data,...args){
      if(data?.protocolVersion===1)window.handleOps.push(data.op);
      if(data?.protocolVersion===1 && data.op==="preview"){
        window.distances.push(data.distance);
        if(window.holdPreview){
          const receive=this.onmessage;
          this.onmessage=event=>{window.issue=event.data.error;window.deliver=()=>{window.deliver=null;receive.call(this,event);};};
        }
      }
      return post.call(this,data,...args);
    };
  });
  const neighbour=async()=>p.evaluate(id=>{
    let geometry;
    for(const scene of window.exactScenes)scene.traverse(o=>{
      if(o.isMesh&&o.userData.meshId===id)geometry=[o.geometry.uuid,o.children.find(c=>c.userData.edgeForMeshId===id)?.geometry.uuid].join(":");
    });
    return geometry;
  },b.shell.id);
  const height=async()=>p.evaluate(id=>{
    let hi=-Infinity;
    for(const scene of window.exactScenes)scene.traverse(o=>{
      if(o.isMesh&&o.userData.meshId===id){
        const pos=o.geometry.attributes.position;
        for(let i=0;i<pos.count;i++)hi=Math.max(hi,pos.getZ(i)+o.position.z);
      }
    });
    return hi;
  },a.shell.id);
  const drag=async (cancel,replacement)=>{
    await run("Top");await run("ZoomExtents");await wait(700);await pick(1,3);
    await run("Front");await run("ZoomExtents");await wait(700);
    const c=await canvas.boundingBox(),k=Math.min(c.width,c.height)/(1.08*Math.hypot(17,5.5,2));
    const pt=await p.evaluate(()=>{
      const g=window.exactScenes.map(s=>s.getObjectByName("RhinoGumball")).find(g=>g?.visible);
      let tip=null;
      g?.traverse(o=>{
        if(o.userData.rhinoHandle?.kind==="move"&&o.userData.rhinoHandle.axisIndex===2){
          const cone=o.parent.children[1];
          tip=cone.getWorldPosition(cone.position.clone()).toArray();
        }
      });
      return tip;
    });
    assert.ok(pt);
    const x=c.x+c.width/2+(pt[0]-8.5)*k,y=c.y+c.height/2-(pt[2]-1)*k;
    const uuid=await neighbour();assert.match(uuid,/^[0-9a-f-]+:[0-9a-f-]+$/i);
    const len=await p.evaluate(()=>window.handleOps.length);
    await p.mouse.move(x,y);await p.mouse.down();
    if(live){
      await p.evaluate(()=>{window.holdPreview=true;window.distances=[];});
      const held=()=>p.waitForFunction(()=>!!window.deliver,null,{timeout:5000});
      if(collapse){
        const invalid=async()=>{
          await held();assert.equal(await p.evaluate(()=>window.issue),"wouldCollapse");
          await p.evaluate(()=>window.deliver());await wait(200);
          assert.equal(await p.locator("[data-exact-preview]").count(),0);
          assert.ok(Math.abs(await height()-.2)<1e-5);
          assert.doesNotMatch(await p.locator(".command-bar__log-text").last().textContent(),/wouldCollapse/);
        };
        await p.mouse.move(x,y+16);await held();
        if(cancel){
          await invalid();await p.mouse.up();await wait(300);
          assert.match(await p.locator(".command-bar__log-text").last().textContent(),/wouldCollapse/);
          await intact();return;
        }
        await p.mouse.move(x,y-19);await wait(140);await invalid();
        await held();await p.evaluate(()=>window.deliver());await wait(240);
        assert.ok(await height()>.2);
        await p.mouse.move(x,y+12);await invalid();
        await p.mouse.move(x,y-13);await held();await p.mouse.up();
        await p.evaluate(()=>window.deliver());await ready.waitFor({timeout:5000});
        await intact();assert.equal(await neighbour(),uuid);
        return uuid;
      }
      await p.mouse.move(x,y-8);await held();
      await p.mouse.move(x,y-27,{steps:14});await wait(200);
      assert.equal(await p.evaluate(()=>window.distances.length),1);
      await p.evaluate(()=>window.deliver());await held();await wait(150);
      assert.ok(Math.abs(await height()-.2)<1e-5,"stale result painted");
      const ds=await p.evaluate(()=>window.distances);
      assert.equal(ds.length,2);assert.ok(ds[1]>ds[0]);
      await p.evaluate(()=>window.deliver());await wait(350);
      const z=await height();console.log("held button, distances / rendered z",ds,z);
      assert.ok(Math.abs(z-.2-ds[1])<1e-5);
      assert.equal(await neighbour(),uuid);assert.equal(await ready.count(),0);
      await intact();
      // Pointer-up races the last outstanding reply. Never confirm sample 2.
      await p.mouse.move(x,y-19);await held();await wait(180);
      assert.ok(Math.abs(await height()-.2)<1e-5);
    }else{await p.mouse.move(x,y-21,{steps:8});await wait(300);}
    assert.ok(await p.getByText(/^ExactResize [+-]/).count());
    if(!live) assert.equal(await p.evaluate(()=>window.handleOps.length),len);
    if(replacement){
      await open(replacement);
      await p.mouse.up();await p.evaluate(()=>window.deliver());await wait(350);
      assert.deepEqual((await save()).canonicalBodies,replacement.canonicalBodies);
      assert.equal(await p.locator("[data-exact-preview]").count(),0);
      assert.equal(await p.evaluate(()=>window.handleOps.filter(op=>op==="commit").length),1);
      return;
    }
    if(cancel) await p.keyboard.press("Escape");
    await p.mouse.up();await wait(400);
    if(live){
      assert.equal(await ready.count(),0);
      await p.evaluate(()=>window.deliver());await wait(350);
      assert.deepEqual(await p.evaluate(n=>window.handleOps.slice(n),len),["open","preview","preview","preview"]);
      if(cancel){await intact();assert.ok(Math.abs(await height()-.2)<1e-5);return;}
      assert.ok(Math.abs(await height()-.2-await p.evaluate(()=>window.distances[2]))<1e-5);
    }else if(cancel){assert.equal(await p.evaluate(()=>window.handleOps.length),len);await intact();return;}
    await ready.waitFor({timeout:5000});
    assert.ok((await ready.innerText()).includes(a.shell.topFace));await intact();
    assert.equal(await neighbour(),uuid);return uuid;
  };
  if(!collapse){await drag(false);await cmd.press("Escape");await intact();}
  await drag(true);
  const uuid=await drag(false);await ready.getByRole("button",{name:"Confirm"}).click();
  await p.locator("[data-exact-preview]").waitFor({state:"detached",timeout:5000});
  const changed=await save();
  assert.notDeepEqual(changed.canonicalBodies[0],a);assert.deepEqual(changed.canonicalBodies[1],b);
  assert.equal(await neighbour(),uuid);
  if(live) assert.equal(await p.evaluate(()=>window.handleOps.filter(op=>op==="commit").length),1);
  else assert.deepEqual(await p.evaluate(()=>window.handleOps),["open","preview","open","preview","commit"]);
  if(live) assert.ok(Math.abs(await height()-.2-await p.evaluate(()=>window.distances.at(-1)))<1e-5);
  await run("Undo");await intact();
  if(collapse){console.log("PASS stale/current collapse → valid, invalid release no write, one commit and Undo",await p.evaluate(()=>window.handleOps));return;}
  if(live) await drag(false,changed);
  console.log("PASS pointer preview, Escape during drag and preview, Save and Undo",await p.evaluate(()=>window.handleOps));
};
