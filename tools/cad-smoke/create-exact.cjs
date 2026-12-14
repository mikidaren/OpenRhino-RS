// CREATE_ONLY=1 node tools/cad-smoke/exact-box.cjs CANONICAL_PORT [LEGACY_PORT]
// First build: VITE_CANONICAL_KERNEL=1. Optional legacy build: VITE_PRISM_WASM=1 only.
module.exports=async function create({p,run,save,open,canvas,wait,cmd,assert,disabled}) {
  await p.evaluate(()=>{
    const post=Worker.prototype.postMessage;
    window.creation=[];
    Worker.prototype.postMessage=function(data,...args){
      if(typeof data?.input==="string"&&data.input.startsWith("{")){
        const r=JSON.parse(data.input);
        if(r.unit==="m"&&r.op)window.creation.push([r.protocolVersion??null,r.op]);
      }
      return post.call(this,data,...args);
    };
  });
  const curve=(id,ring)=>({id,name:id,kind:"Polyline",closed:true,layer:"Default",points:ring.map(([x,y])=>({x,y,z:0}))});
  const curves=[curve("hole",[[2,1],[4,1],[4,2],[2,2]]),curve("slab",[[0,0],[6,0],[6,4],[0,4]])];
  const load=async doc=>{
    await open(doc);
    await p.waitForFunction(()=>/Opened project/.test([...document.querySelectorAll(".command-bar__log-text")].at(-1)?.textContent),null,{timeout:8000});
  };
  await load({...await save(),curves});
  await run("SelAll");await run("ExactExtrude 0.2 Hole");
  await p.getByText(/Rust (B-Rep|Prism) · 4[.]4/).first().waitFor({timeout:6000});
  const slab=await save();
  assert.equal(slab.schemaVersion,disabled?3:5);
  assert.deepEqual(slab.curves,[]);
  const bodies=disabled?"exactBodies":"canonicalBodies";
  assert.equal(slab[bodies].length,1);
  await run("Undo");
  const undone=await save();
  assert.equal(undone.schemaVersion,2);assert.deepEqual(undone.curves,curves);assert.deepEqual(undone.meshes,[]);
  await run("Redo");assert.deepEqual((await save())[bodies],slab[bodies]);
  await run("ExactBox 4 3 2 Origin=15,0,0 Yaw=0");
  await p.getByText(/Rust (B-Rep|Prism) · 24/).first().waitFor({timeout:6000});
  const both=await save();
  const calls=await p.evaluate(()=>window.creation);
  console.log("Constructors",calls);
  assert.equal(both.schemaVersion,disabled?4:5);
  if(disabled){
    assert.deepEqual(calls,[[null,"createPiercedProfile"],[null,"createBox"]]);
    assert.deepEqual(both.exactBodies.map(o=>o.version),[4,2]);assert.equal(both.canonicalBodies,undefined);
    console.log("PASS legacy constructors");return;
  }
  assert.deepEqual(calls,[[1,"createProfile"],[1,"createBox"]]);
  assert.equal(both.exactBodies,undefined);
  const [a,b]=both.canonicalBodies;
  assert.deepEqual(a,slab.canonicalBodies[0]);assert.deepEqual(b.placement.origin,{x:15,y:0,z:0});
  await run("ExactBox 4 3 2 Origin=30,0,0 Yaw=0");
  assert.deepEqual((await save()).canonicalBodies,[a,b]);
  await run("Top");await run("ZoomExtents");await wait(650);
  const c=await canvas.boundingBox(),s=Math.min(c.width,c.height)/(1.08*Math.hypot(17,5.5,2));
  await p.keyboard.down("Control");await p.keyboard.down("Shift");
  await p.mouse.click(c.x+c.width/2-7.5*s,c.y+c.height/2-1.75*s);
  await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait();
  await run("ExactResize -.05 Preview");
  const panel=p.locator('[data-exact-preview="ready"]');
  await panel.waitFor({timeout:6000});
  const text=await panel.innerText();
  assert.ok(text.includes(a.shell.topFace)&&Math.abs(Number(/([\d.]+) m³/.exec(text)?.[1])-3.3)<1e-9,text);
  assert.deepEqual((await save()).canonicalBodies,[a,b]);
  await panel.getByRole("button",{name:"Confirm"}).press("Enter");await wait();
  const changed=await save();
  assert.notDeepEqual(changed.canonicalBodies[0],a);
  assert.deepEqual(changed.canonicalBodies[1],b);
  await load(changed);assert.deepEqual((await save()).canonicalBodies,changed.canonicalBodies);
  const legacy=require("./legacy-exact-v4.json");
  await load({...legacy,schemaVersion:3,meshes:[legacy.meshes[0]],exactBodies:[legacy.exactBodies[0]]});
  const migrated=await save();
  assert.equal(migrated.schemaVersion,5);assert.equal(migrated.exactBodies,undefined);
  assert.equal(migrated.canonicalBodies[0].shell.id,legacy.meshes[0].id);
  console.log("PASS canonical creation, undo to both curves, resize A only, reopen and v3 migration");
};
