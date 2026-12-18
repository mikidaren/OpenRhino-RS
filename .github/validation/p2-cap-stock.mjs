// No-build stock Chromium Cap witness. Real chooser, pointer and command
// inputs; never write model state, intercept requests or invoke Rust directly.
import assert from "node:assert/strict";
import {mkdir,readFile,writeFile} from "node:fs/promises";
import {resolve,join} from "node:path";
import {createHash} from "node:crypto";

const seedHash="e759322da3c81abcf4082ec77ea8ad651ee6c271577a15cb1308cff0e88465f9";
const knownWasmHash="90ce8cc7a6fc10811172c5d2af74bf3d69be40ef9dff533f1369eb3a3d6354e5";
const bodyId="independent-triangle";
const expectedEdgeId="0:1:top";
const hash=b=>createHash("sha256").update(b).digest("hex");

const [url,fixture,dir]=process.argv.slice(2);
if(!url||!fixture||!dir)throw Error("Usage: node stock-cap.mjs VERIFIED_APP_URL CAP_SEED.tomo3d.json EVIDENCE_DIR");
const expectedWasm=process.env.EXPECTED_WASM_SHA256??knownWasmHash;
assert(/^[0-9a-f]{64}$/.test(expectedWasm));
const seedPath=resolve(fixture),out=resolve(dir);
const seed=await readFile(seedPath);
assert.equal(hash(seed),seedHash,"Only the verified open-shell fixture is admissible");
await mkdir(out,{recursive:true});
const {chromium}=await import(process.env.PLAYWRIGHT_IMPORT??"playwright");
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROMIUM_EXECUTABLE||undefined,
  args:["--no-sandbox","--enable-webgl","--use-gl=angle","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
const page=await browser.newPage({viewport:{width:1280,height:896},deviceScaleFactor:1,acceptDownloads:true});
const received=[];
page.on("response",r=>{
  if(/\/prism_bg-[^/?]+\.wasm(?:\?|$)/.test(r.url())&&r.ok())received.push(r.body());
});
const history=page.locator(".command-bar__history");
const timeoutMs=25000;
const log=(substring)=>history.getByText(substring,{exact:false}).last().waitFor({state:"visible",timeout:timeoutMs});
async function type(command){
  const input=page.locator("input.command-bar__input");
  assert.equal(await input.count(),1);
  await input.click();
  await input.press("Control+a");
  await input.press("Backspace");
  await input.pressSequentially(command,{delay:13});
  assert.equal(await input.inputValue(),command,`Stock command input did not accept ${command}`);
  await input.press("Enter");
}
async function save(name){
  const [download]=await Promise.all([page.waitForEvent("download",{timeout:timeoutMs}),type("Save")]);
  assert(download.suggestedFilename().endsWith(".tomo3d.json"));
  const path=join(out,name+".tomo3d.json");
  await download.saveAs(path);
  const data=await readFile(path);
  const file=JSON.parse(data);
  assert.equal(file.schemaVersion,"tomo3d.project.kernel-session/2");
  assert.deepEqual(file.projectMetadata.meshes,[]);
  assert.deepEqual(file.projectMetadata.curves,[]);
  const journal=JSON.parse(file.kernelCheckpoint);
  assert.equal(journal.schema,"tomo.session-replay/1");
  assert.equal(journal.revision,file.kernelRevision);
  assert.equal(journal.entries.length,journal.revision);
  return {file,journal,sha256:hash(data)};
}
function last(saved){
  const entry=saved.journal.entries.at(-1);
  const [reply,depth,bodies]=JSON.parse(entry.witness);
  return {command:JSON.parse(entry.command),reply,depth,bodies};
}

// Derive a click only from actual stock Top-view screenshot pixels. The
// solid shaded top face of the known right-ish triangle provides a stable
// silhouette. No camera, Rust buffer, or React internals are inspected.
async function silhouette(canvas){
  const shot=await canvas.screenshot({path:join(out,"cap-top-before.png")});
  const box=await canvas.boundingBox();assert(box,"Canvas invisible");
  const shape=await page.evaluate(async image=>{
    const img=await createImageBitmap(new Blob([Uint8Array.from(atob(image),x=>x.charCodeAt(0))],{type:"image/png"}));
    const bitmap=new OffscreenCanvas(img.width,img.height);
    const ctx=bitmap.getContext("2d",{willReadFrequently:true});
    ctx.drawImage(img,0,0);
    const {data}=ctx.getImageData(0,0,img.width,img.height),w=img.width,h=img.height;
    const rgb=(x,y)=>{const i=4*(y*w+x);return [data[i],data[i+1],data[i+2]];};
    const hist=new Map();
    for(let y=16;y<h-16;y++)for(let x=16;x<w-16;x++){
      const [r,g,b]=rgb(x,y);
      if(r<80||b-r<8||g-r<2||r>225)continue;
      const key=r*65536+g*256+b;hist.set(key,(hist.get(key)||0)+1);
    }
    const [winner]=[...hist].sort((a,b)=>b[1]-a[1]);
    if(!winner||winner[1]<2000)return undefined;
    const color=[winner[0]>>16,winner[0]>>8&255,winner[0]&255];
    const same=(x,y)=>rgb(x,y).every((v,i)=>Math.abs(v-color[i])<=2);
    const rows=[];
    for(let y=16;y<h-16;y++){
      let lo=w,hi=-1,n=0;
      for(let x=16;x<w-16;x++)if(same(x,y)){lo=Math.min(lo,x);hi=x;n++;}
      if(n>10&&n/(hi-lo+1)>.9)rows.push({y,lo,hi});
    }
    if(rows.length<30)return undefined;
    const get=q=>rows[Math.floor(q*(rows.length-1))];
    const top=get(.18),mid=get(.52),lower=get(.82);
    if(mid.hi-mid.lo<35||!(top.hi<mid.hi&&mid.hi<lower.hi&&top.lo>mid.lo&&mid.lo>lower.lo))return undefined;
    return {w,h,edge:{x:mid.hi-1,y:mid.y},inside:{x:(mid.lo+mid.hi)/2,y:mid.y},samples:[top,mid,lower]};
  },shot.toString("base64"));
  if(!shape)throw Error("Cannot prove the visible projected triangle/free side in Top view. No click guessed. Inspect cap-top-before.png.");
  const absolute=p=>({x:box.x+p.x*box.width/shape.w,y:box.y+p.y*box.height/shape.h});
  return {edge:absolute(shape.edge),inside:absolute(shape.inside),raster:shape};
}

try{
  await page.goto(url,{waitUntil:"domcontentloaded"});
  const [dialog]=await Promise.all([page.waitForEvent("filechooser",{timeout:timeoutMs}),type("Open")]);
  const input=await dialog.element().evaluate(el=>({accept:el.accept,label:el.getAttribute("aria-label")}));
  assert(input.accept.includes(".tomo3d.json"),"Expected real project chooser");
  const projectName=JSON.parse(seed.toString("utf8")).projectMetadata.name;
  await dialog.setFiles(seedPath);
  await log(`Opened project “${projectName}”`);
  await page.locator("input.command-bar__input").waitFor({state:"visible",timeout:timeoutMs});
  await history.getByText(/Cap|skp-before|打开|Opened/i).last().waitFor({state:"visible",timeout:timeoutMs});
  // Save proves completed exact cold Open; a log alone is never sufficient.
  const before=await save("cap-before");
  assert.equal(before.journal.revision,1);
  const stored=JSON.parse(seed.toString("utf8"));
  assert.deepEqual(before.journal,JSON.parse(stored.kernelCheckpoint));
  const baseline=last(before).bodies[0][1].body;
  assert.equal(baseline.shells[0].kind,"open");
  const actualWasmHashes=await Promise.all(received.map(async p=>hash(await p)));
  assert(actualWasmHashes.includes(expectedWasm),"Stock page did not actually load the pinned exact WASM.");

  await type("Top");
  const topPill=page.locator(".vp-title-pill:visible");
  await topPill.filter({hasText:/^\s*Top\s*$/}).waitFor({state:"visible",timeout:timeoutMs});
  assert.equal(await topPill.count(),1,"Expected one single Top view");
  const zoomEvents=history.getByText("ZoomExtents: fitting all objects",{exact:false});
  const zoomCount=await zoomEvents.count();
  await type("ZoomExtents");
  await zoomEvents.nth(zoomCount).waitFor({state:"visible",timeout:timeoutMs});
  const canvas=page.locator("canvas:visible");
  assert.equal(await canvas.count(),1,"Run with one real modeling canvas; no hidden view selection.");
  await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
  await page.screenshot({path:join(out,"cap-stock-top.png")});
  const hit=await silhouette(canvas);
  assert(await canvas.evaluate((el,p)=>el.ownerDocument.elementFromPoint(p.x,p.y)===el,hit.edge),"Expected actual active canvas under edge click");
  const edgeEvents=history.getByText("Exact edge selected.",{exact:false});
  const edgeCount=await edgeEvents.count();
  await page.keyboard.down("Control");await page.keyboard.down("Shift");
  try{await page.mouse.click(hit.edge.x,hit.edge.y);}
  finally{await page.keyboard.up("Shift");await page.keyboard.up("Control");}
  await edgeEvents.nth(edgeCount).waitFor({state:"visible",timeout:timeoutMs});
  await type("Cap");
  await log("Exact Cap: published.");
  const capped=await save("cap-after");
  assert.equal(capped.journal.revision,2);
  assert.deepEqual(capped.journal.entries.slice(0,1),before.journal.entries);
  const edit=last(capped);
  assert.equal(edit.command.type,"cap");
  assert.equal(edit.command.target.body,bodyId);
  assert.equal(edit.command.target.edge,expectedEdgeId,"Stock picker did not mint the fixture right-diagonal top free edge");
  assert.match(edit.command.new_face,/^cap-face:[0-9a-f-]{36}$/i);
  assert.equal(edit.reply.base_revision,1);
  assert.deepEqual(edit.reply.output.change.upserted,[bodyId]);
  assert.deepEqual(edit.reply.output.change.removed,[]);
  assert.deepEqual(edit.depth,[2,0]);
  assert.equal(edit.bodies.length,1);
  const closed=edit.bodies[0][1].body;
  assert.equal(closed.id,bodyId);
  assert.equal(closed.shells[0].kind,"outer");
  assert.equal(closed.faces.length,baseline.faces.length+1);
  assert.equal(edit.reply.output.change.topology.created.length,6);
  assert(closed.coedges.every(c=>c.twin!==null));
  assert.deepEqual(closed.edges,baseline.edges);
  assert.deepEqual(closed.vertices,baseline.vertices);
  // Normal whole-body click followed by the stock exact measurement command.
  await page.mouse.click(hit.inside.x,hit.inside.y);
  await log("Exact body selected.");
  await type("Volume");
  await log("Exact Volume:");
  const volumeText=(await history.getByText("Exact Volume:",{exact:false}).last().innerText()).replaceAll(",","");
  const m=/Exact Volume:\s*([0-9.]+(?:e[+-]?\d+)?)\s*(mm|cm|m|ft|in)³/.exec(volumeText);
  assert(m,"Exact Rust volume was not reported in recognized document units.");
  const metres={m:1,mm:.001,cm:.01,ft:.3048,in:.0254};
  const volumeM3=Number(m[1])*metres[m[2]]**3;
  // Formatting can round to three decimals in display units, especially ft/in.
  assert(Math.abs(volumeM3-12)<=Math.max(1e-7,0.5e-3*metres[m[2]]**3),"Exact Cap volume differs from 12 m³");

  await type("Undo");
  const undone=await save("cap-undo");
  assert.equal(undone.journal.revision,3);
  assert.deepEqual(undone.journal.entries.slice(0,2),capped.journal.entries);
  const undo=last(undone);
  assert.deepEqual(undo.command,{type:"undo"});
  assert.deepEqual(undo.depth,[1,1]);
  assert.deepEqual(undo.bodies[0][1].body,baseline);
  assert.deepEqual(undo.reply.output.change.upserted,[bodyId]);
  assert.deepEqual(undo.reply.output.change.removed,[]);
  const result={stockBrowser:true,picker:input.label,bodyId,edgeId:edit.command.target.edge,
    volumeM3,exactVolumeText:volumeText,noOrdinarySceneGeometry:true,undoRestoredOpen:true,
    revisions:[1,2,3],seedSha256:seedHash,wasmSha256:expectedWasm,archiveSha256:[before.sha256,capped.sha256,undone.sha256],
    pointer:hit};
  await writeFile(join(out,"cap-browser-witness.json"),JSON.stringify(result,null,2)+"\n");
  console.log(JSON.stringify(result));
}catch(error){
  await page.screenshot({path:join(out,"cap-stock-unexpected.png")}).catch(()=>{});
  const visible=await history.innerText().catch(()=>"");
  console.error("Stock exact Cap witness stopped; no fallback or synthetic pick: "+error.message+"\n"+visible);
  process.exitCode=1;
}finally{await browser.close();}
