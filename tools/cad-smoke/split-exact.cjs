// SPLIT_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT (VITE_CANONICAL_KERNEL=1).
module.exports=async function split({p,run,open,save,canvas,wait,cmd,assert}){
  const outline=(id,xy)=>({id,name:id,kind:"Polyline",closed:true,layer:"Default",points:xy.map(([x,y])=>({x,y,z:0}))});
  const curves=[outline("slab",[[0,0],[8,0],[8,6],[5,6],[5,2],[3,2],[3,6],[0,6]]),
    outline("first",[[1,1],[2,1],[2,3],[1,3]]),outline("other",[[6,5],[7,5],[7,2],[6,2]])];
  const load=async d=>{
    await open(d);
    await p.waitForFunction(()=>/Opened project/.test([...document.querySelectorAll(".command-bar__log-text")].at(-1)?.textContent),null,{timeout:7000});
  };
  const frame=async()=>{
    await run("Top");await run("ZoomExtents");await wait(500);
  };
  const pick=async()=>{
    const c=await canvas.boundingBox(), k=Math.min(c.width,c.height)/(1.08*Math.hypot(17,7.5,2));
    await p.mouse.click(c.x+c.width/2+(4-8.5)*k,c.y+c.height/2-(1-2.25)*k); await wait();
  };
  const ready=p.locator('[data-exact-preview="ready"]');
  const command="ExactSplitThickness 0.08 Preview";
  await load({...await save(),curves});await run("SelAll");await run("ExactExtrude 0.2 Holes");
  await p.getByText(/Rust B-Rep · 7(?:[.]0+)? m³/).first().waitFor({timeout:7000});
  await run("ExactBox 4 3 2 Origin=15,0,0 Yaw=0");
  await p.getByText(/Rust B-Rep · 24(?:[.]0+)? m³/).first().waitFor({timeout:7000});
  const original=await save(), [source,neighbour]=original.canonicalBodies;
  assert.equal(original.schemaVersion,5);assert.equal(original.canonicalBodies.length,2);
  const same=async expected=>{
    const saved=await save();
    assert.deepEqual(saved.canonicalBodies,expected.canonicalBodies);
    assert.deepEqual(saved.meshes,expected.meshes);
  };
  await run("SelAll");await run(command);assert.equal(await ready.count(),0);await same(original);
  await run("SelNone");await frame();await pick();
  await run("ExactSplitThickness 0.08");await same(original);assert.equal(await ready.count(),0);
  // Hold the actual Rust answer until a new object selection owns the UI.
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    Worker.prototype.postMessage=function(data,...args){
      if(data?.input?.includes('"splitThickness"')){
        Worker.prototype.postMessage=post;
        const receive=this.onmessage;
        this.onmessage=e=>{
          if(e.data.id!==data.id)return receive.call(this,e);
          this.onmessage=receive;
          window.releaseSplit=()=>receive.call(this,e);
        };
      }
      return post.call(this,data,...args);
    };
  });
  await run(command);await p.waitForFunction(()=>!!window.releaseSplit,null,{timeout:6000});
  await same(original);
  await run("SelNone");await p.evaluate(()=>window.releaseSplit());await wait();
  assert.equal(await ready.count(),0);await same(original);
  await pick();
  await run(command);await ready.waitFor({timeout:6000});
  console.log("split preview",await ready.innerText());
  assert.match(await ready.innerText(),/0[.]08 m from local base .*2[.]8 [+] 4[.]2 m³/);
  await same(original);await cmd.press("Escape");await wait();
  assert.equal(await ready.count(),0);await same(original);
  await run(command);await ready.waitFor({timeout:6000});
  const visible=async()=>{
    await wait(600);
    return p.evaluate(()=>{
      const rows={};
      for(const scene of window.exactScenes)scene.traverseVisible(o=>{
        if(!o.isMesh || !o.userData.meshId)return;
        const position=o.geometry.getAttribute("position");
        const z=Array.from({length:position.count},(_,i)=>position.getZ(i)+o.position.z);
        rows[o.userData.meshId]=[Math.min(...z),Math.max(...z)].map(n=>+n.toFixed(6));
      });
      return rows;
    });
  };
  const preview=await visible();
  await ready.getByRole("button",{name:"Confirm"}).press("Enter");
  await ready.waitFor({state:"detached",timeout:6000});
  const edited=await save(), [lo,hi,b]=edited.canonicalBodies;
  assert.equal(edited.canonicalBodies.length,3);
  assert.equal(new Set([lo.shell.id,hi.shell.id,b.shell.id,source.shell.id]).size,4);
  assert.deepEqual(b,neighbour);assert.deepEqual(edited.meshes[2],original.meshes[1]);
  assert.equal(hi.shell.topFace,source.shell.topFace);
  assert.equal(lo.placement.origin.z,0);assert.equal(hi.placement.origin.z,.08);
  for(const body of [lo,hi])assert.equal(body.faces.find(f=>f.id===body.shell.topFace).loops.length,3);
  assert.equal(edited.identity,undefined);
  const spans={[lo.shell.id]:[0,.08],[hi.shell.id]:[.08,.2],[b.shell.id]:[0,2]};
  console.log("preview z ranges",preview);
  assert.deepEqual(preview,spans);
  assert.deepEqual(await visible(),spans);
  // A vertical ray must miss both openings and the notch on each child,
  // not merely see three loop records. Ignore projected zero-area walls.
  function covered(mesh,x,y){
    const cross=([a,b],[c,d])=>(c-a)*(y-b)-(d-b)*(x-a);
    for(let i=0;i<mesh.indices.length;i+=3){
      const [A,B,C]=mesh.indices.slice(i,i+3).map(n=>mesh.positions[n]);
      const signs=[cross(A,B),cross(B,C),cross(C,A)];
      if(Math.abs(signs[0]+signs[1]+signs[2])>1e-7 &&
        (Math.min(...signs)>=-1e-7 || Math.max(...signs)<=1e-7)) return true;
    }
    return false;
  }
  for(const mesh of edited.meshes.slice(0,2)) {
    for(const xy of [[1.5,2],[6.5,3.5],[4,4]])assert.equal(covered(mesh,...xy),false);
    assert.equal(covered(mesh,4,1),true);
  }
  assert.match(await run("Delete"),/whole exact solids/);await same(edited);
  await run("Undo");await same(original);await run("Redo");await same(edited);
  await load(edited);await same(edited);assert.deepEqual(await visible(),spans);
  assert.match(await run("Volume"),/Volume total: 31(?:[.]0+)?/);
  console.log("PASS split: two holes, 2.8 + 4.2, neighbour intact, no selected fragment, Undo/Redo/Open");
};
