// MIGRATE_ONLY=1 node tools/cad-smoke/exact-box.cjs ON_PORT [OFF_PORT], localhost VITE_PRISM_WASM=1 VITE_CANONICAL_KERNEL=1 (second port: canonical flag off), playwright-core + CHROMIUM_PATH.
// Fixture: #379 real Save, 6×4×0.2 slab minus 2×1 hole, and a 4×3×2 placed box at (15,0,0).
// Before migration the expected failure is zero canonical graphs. LEGACY_CONTROL=1 only validates the old harness.
// Reuse exact-box.cjs's real command, file, viewport and WebGL helpers.
// LegacyControl only exercises the harness. It never qualifies the migration.
module.exports=async function migrate({p,run,save,open,canvas,wait,cmd,assert,disabled,valid}){
 const old=require("./legacy-exact-v4.json");
 const [a,b]=old.meshes.map(m=>m.id);
 const control=process.env.LEGACY_CONTROL==="1";
 const tables=["vertices","edges","coedges","loops","faces"];
 function bodies(doc) {
   const found=new Map();
   if(control) return new Map(doc.exactBodies.map(r=>[r.body.local?.shellId??r.body.shellId,r]));
   assert.equal(doc.schemaVersion,5);
   assert.ok(!("exactBodies" in doc));
   assert.equal(doc.canonicalBodies.length,2);
   function visit(v) {
     if(!v||typeof v!=="object")return;
     if(v.format==="tomo.brep/1"){
       assert.ok(!found.has(v.shell.id),"duplicate graph authority");
       found.set(v.shell.id,v);return;
     }
     Object.values(v).forEach(visit);
   }
   visit(doc);
   assert.deepEqual([...found.keys()].sort(),[a,b].sort(),"legacy model did not migrate to two canonical bodies");
   return found;
 }
 function canonical(doc,id) {
   const graph=structuredClone(bodies(doc).get(id));
   if(!control)for(const name of tables) graph[name].sort((x,y)=>x.id.localeCompare(y.id));
   return graph;
 }
 function same(doc,ref) {
   for(const id of [a,b])assert.deepEqual(canonical(doc,id),canonical(ref,id));
 }
 const ready=p.locator('[data-exact-preview="ready"]');
 const pick=async()=>{
   await run("Top");await run("ZoomExtents");await wait(600);
   const c=await canvas.boundingBox(), s=Math.min(c.width,c.height)/(1.08*Math.hypot(17,5.5,2));
   await p.keyboard.down("Control");await p.keyboard.down("Shift");
   await p.mouse.click(c.x+c.width/2-7.5*s,c.y+c.height/2-1.75*s);
   await p.keyboard.up("Shift");await p.keyboard.up("Control");await wait(300);
   assert.match(await p.locator(".command-bar__log-text").last().textContent(),/Sub-object selected: Face/);
 };
 const preview=async(delta,volume)=>{
   await run("ExactResize "+delta+" Preview");await ready.waitFor({timeout:6000});
   const text=await ready.innerText();
   assert.ok(text.includes(a+"/face/z+"),text);
   assert.ok(Math.abs(Number(/([\d.]+) m³/.exec(text)?.[1])-volume)<1e-8,text);
 };
 const load=async doc=>{
   await open(doc);
   await p.waitForFunction(()=>/Opened project/.test([...document.querySelectorAll(".command-bar__log-text")].at(-1)?.textContent),null,{timeout:9000});
 };
 if(disabled) {
   assert.equal(valid.schemaVersion,5);
   await run("Box 4 3 2");
   const keep=await save();
   assert.equal(keep.meshes.length,1);
   await open(valid);
   await p.getByText(/Enable the canonical B-Rep kernel/).first().waitFor({timeout:6000});
   const current=await save();
   assert.equal(current.schemaVersion,2);
   assert.deepEqual(current.meshes,keep.meshes);
   assert.equal(current.canonicalBodies,undefined);
   console.log("PASS disabled reader preserved original mesh");
   return;
 }
 await load(old);
 const migrated=await save();
 const graphs=bodies(migrated);
 if(!control){
   const shuffled=structuredClone(migrated);
   for(const graph of bodies(shuffled).values()) for(const name of tables) graph[name].reverse();
   for(const mesh of shuffled.meshes)for(const v of mesh.positions)v[0]+=12345;
   await load(shuffled);
   assert.match(await p.locator(".command-bar__log-text").last().textContent(),/Opened project/);
   const reordered=await save();
   same(reordered,migrated);
   for(const mesh of reordered.meshes)assert.ok(mesh.positions.every(v=>v[0]<30));
   assert.equal(graphs.get(a).shell.topFace,a+"/face/z+");
   assert.deepEqual(graphs.get(b).placement.origin,{x:15,y:0,z:0});
 }
 await pick();await preview("-.05",3.3);same(await save(),migrated);
 await ready.getByRole("button",{name:"Confirm"}).press("Enter");await wait();
 const changed=await save();
 assert.deepEqual(canonical(changed,b),canonical(migrated,b));
 assert.notDeepEqual(canonical(changed,a),canonical(migrated,a));
 if(!control){
   const topology=g=>({...g,vertices:g.vertices.map(({id})=>id)});
   assert.deepEqual(topology(canonical(changed,a)),topology(canonical(migrated,a)));
 }
 if(!control){
   const corrupt=structuredClone(old);
   corrupt.exactBodies[1].body.local.solid={invalid:true};
   await open(corrupt);
   await p.getByText(/invalidBody/).first().waitFor({timeout:5000});
   same(await save(),changed);
 }
 await run("Undo");same(await save(),migrated);
 await load(changed);same(await save(),changed);await pick();
 // Keep a real computed reply. Force the port's error branch, then replay the
 // old reply only after a replacement worker has answered a different request.
 await p.evaluate(()=>{
   const post=Worker.prototype.postMessage;
   Worker.prototype.postMessage=function(data,...rest) {
     const op=typeof data?.input==="string"&&data.input.startsWith("{")?JSON.parse(data.input).op:data?.op;
     if(op==="resizeFace"||op==="preview"){
       if(!window.testPort) {
         window.testPort=this;
         const deliver=this.onmessage;
         this.onmessage=e=>{
           if(e.data?.id!==data.id)return deliver.call(this,e);
           this.onmessage=deliver;
           window.deliverLate=()=>deliver.call(this,e);
           window.oldReply=e.data;
         };
       }else if(this!==window.testPort)window.freshPort=true;
     }
     return post.call(this,data,...rest);
   };
 });
 await run("ExactResize .05 Preview");
 await p.waitForFunction(()=>!!window.oldReply,null,{timeout:6000});
 await p.evaluate(()=>window.testPort.onerror(new ErrorEvent("error",{message:"simulated worker fault"})));
 await p.locator("[data-exact-preview]").waitFor({state:"detached",timeout:6500});same(await save(),changed);
 await preview("-.05",2.2);
 assert.ok(await p.evaluate(()=>window.freshPort));
 await p.evaluate(()=>window.deliverLate());
 await wait(400);
 assert.match(await ready.innerText(),/2[.]19|2[.]2/);
 await cmd.press("Escape");same(await save(),changed);
 console.log(control?"PASS harness legacy only":"PASS canonical migration",a,b);
 return changed;
};
